//! Instruction lowering checks using the image-load fixture's root constants and UAV sink.

use super::int_image_load_tests::{
    dxil_names, dxil_records, emit_image_load_cs, emit_program, image_program, s_mov_b32, vop1,
    vop2, vop3, vop3p,
};
use crate::emit::validator::Validator;
use crate::ir;
use crate::native::{HwStage, StageIo};

fn emits_half_type(dxil: &[u8]) -> bool {
    let mut found = false;
    dxil_records(dxil, |block, code, ops| {
        found |= (block, code, ops) == (17, 10, &[]);
    });
    found
}

#[test]
fn rdna4_f16_lowering_emits_native_half_and_matching_sfi0() {
    // v_add_f16 v0, v1, v2; v_max_f16 v0, v0, v1.
    let body = [vop2(0x32, 0, 2, 256 + 1), vop2(0x39, 0, 1, 256)];
    let plain = crate::emit::rdna4::with_test_enabled(false, || emit_image_load_cs(&body));
    let plain_names = dxil_names(&plain);
    assert!(plain_names.iter().any(|n| n == "dx.op.legacyF16ToF32"));

    let native = crate::emit::rdna4::with_test_enabled(true, || emit_image_load_cs(&body));
    let names = dxil_names(&native);
    assert!(names.iter().any(|n| n == "dx.op.binary.f16"), "{names:?}");
    assert!(
        !names.iter().any(|n| n == "dx.op.legacyF16ToF32"),
        "{names:?}"
    );
    assert!(
        !names.iter().any(|n| n == "dx.op.legacyF32ToF16"),
        "{names:?}"
    );
    let mut half_type = false;
    dxil_records(&native, |block, code, ops| {
        half_type |= (block, code, ops) == (17, 10, &[]);
    });
    assert!(half_type, "LLVM TYPE_CODE_HALF was not emitted");

    let container = crate::Container::parse(&native).expect("emitted DXBC");
    let sfi0 = container.part(crate::FourCC::SFI0).expect("SFI0").data;
    let features = u64::from_le_bytes(sfi0[..8].try_into().expect("SFI0 u64"));
    assert_ne!(
        features & super::flags::NATIVE_LOW_PRECISION_FEATURE,
        0,
        "NativeLowPrecision missing: {features:#x}"
    );
}

#[test]
fn rdna4_native_fma_and_packed_integer_paths_emit_16bit_dxil() {
    let mut fma = vop3(0x34b, 0, 256 + 1, 256 + 2, 256 + 3).to_vec();
    fma.extend(vop3p(0x0e, 0, 256, 256 + 2, 256 + 3));
    let dxil = crate::emit::rdna4::with_test_enabled(true, || emit_image_load_cs(&fma));
    let names = dxil_names(&dxil);
    assert!(names.iter().any(|n| n == "dx.op.tertiary.f16"), "{names:?}");
    assert!(
        !names.iter().any(|n| n == "dx.op.legacyF16ToF32"),
        "{names:?}"
    );
    assert!(
        !names.iter().any(|n| n == "dx.op.legacyF32ToF16"),
        "{names:?}"
    );

    // v_pk_add_i16 v0, v1, v2; v_pk_max_u16 v0, v0, v1.
    let mut ints = vop3p(0x02, 0, 256 + 1, 256 + 2, 0).to_vec();
    ints.extend(vop3p(0x0c, 0, 256, 256 + 1, 0));
    let dxil = crate::emit::rdna4::with_test_enabled(true, || emit_image_load_cs(&ints));
    let mut i16_type = false;
    dxil_records(&dxil, |block, code, ops| {
        i16_type |= (block, code, ops) == (17, 7, &[16]);
    });
    assert!(i16_type, "LLVM i16 was not emitted");
    let container = crate::Container::parse(&dxil).expect("emitted DXBC");
    let sfi0 = container.part(crate::FourCC::SFI0).expect("SFI0").data;
    let features = u64::from_le_bytes(sfi0[..8].try_into().expect("SFI0 u64"));
    assert_ne!(features & super::flags::NATIVE_LOW_PRECISION_FEATURE, 0);
}

#[test]
fn rdna4_f16_respects_rounding_mode_and_half_output_scaling() {
    let [add0, add1] = vop3(0x132, 0, 256 + 1, 256 + 2, 0);
    let has = |names: &[String], name: &str| names.iter().any(|n| n == name);

    // MODE.fp16 = round-toward-zero (field value 3 at bits 3:2), then v_add_f16.
    // s_setreg_imm32_b32 takes the field value before applying hwreg's offset.
    let hw_mode_fp16 = 1 | 2 << 6 | 1 << 11;
    let set_rtz = [0xB000_0000 | 0x15 << 23 | hw_mode_fp16, 3];
    let rtz = crate::emit::rdna4::with_test_enabled(true, || {
        emit_image_load_cs(&[set_rtz.as_slice(), &[add0, add1]].concat())
    });
    let names = dxil_names(&rtz);
    assert!(has(&names, "dx.op.legacyF16ToF32"), "{names:?}");
    assert!(!has(&names, "dx.op.binary.f16"), "{names:?}");

    // A runtime MODE value is not known to be RNE and must also fall back.
    let set_dynamic = 0xB000_0000 | 0x13 << 23 | hw_mode_fp16;
    let dynamic = crate::emit::rdna4::with_test_enabled(true, || {
        emit_image_load_cs(&[set_dynamic, add0, add1])
    });
    let names = dxil_names(&dynamic);
    assert!(has(&names, "dx.op.legacyF16ToF32"), "{names:?}");
    assert!(!has(&names, "dx.op.binary.f16"), "{names:?}");

    // Scaling after the native rounding would double-round subnormals at 0.5x.
    let half_scale = [add0, add1 | 3 << 27];
    let scaled = crate::emit::rdna4::with_test_enabled(true, || emit_image_load_cs(&half_scale));
    let names = dxil_names(&scaled);
    assert!(has(&names, "dx.op.legacyF16ToF32"), "{names:?}");
    assert!(!has(&names, "dx.op.binary.f16"), "{names:?}");

    for omod in [1, 2] {
        // abs(src0), neg(src1), omod, clamp, and a high-half destination.
        let word0 = add0 | 1 << 8 | 1 << 14 | 1 << 15;
        let word1 = add1 | 1 << 30 | omod << 27;
        let dxil =
            crate::emit::rdna4::with_test_enabled(true, || emit_image_load_cs(&[word0, word1]));
        let names = dxil_names(&dxil);
        assert!(emits_half_type(&dxil), "omod {omod}: {names:?}");
        assert!(has(&names, "dx.op.unary.f16"), "omod {omod}: {names:?}");
        assert!(!has(&names, "dx.op.legacyF16ToF32"), "{names:?}");
    }
}

#[test]
fn rdna4_packed_f16_selectors_and_high_negation_stay_native() {
    // v_pk_add_f16 v0, hi(v1), lo(v2) with neg_hi on both sources, then
    // v_pk_fma_f16 reading the opposite halves and clamping.
    let [add0, add1] = vop3p(0x0f, 0, 256 + 1, 256 + 2, 0);
    let [fma0, fma1] = vop3p(0x0e, 0, 256, 256 + 2, 256 + 3);
    let body = [
        add0 | 1 << 11 | 0b011 << 8,
        add1 | 1 << 28,
        fma0 | 1 << 15,
        fma1 | 0b11 << 27,
    ];
    let dxil = crate::emit::rdna4::with_test_enabled(true, || emit_image_load_cs(&body));
    let names = dxil_names(&dxil);
    assert!(emits_half_type(&dxil), "{names:?}");
    assert!(names.iter().any(|n| n == "dx.op.tertiary.f16"), "{names:?}");
    assert!(names.iter().any(|n| n == "dx.op.unary.f16"), "{names:?}");
    assert!(
        !names.iter().any(|n| n == "dx.op.legacyF16ToF32"),
        "{names:?}"
    );
    assert!(
        !names.iter().any(|n| n == "dx.op.legacyF32ToF16"),
        "{names:?}"
    );
}

#[test]
fn plain_integer_workaround_stays_on_older_amd_only() {
    use super::plain_ints_for;
    assert!(plain_ints_for(None, true, false));
    assert!(!plain_ints_for(None, true, true));
    assert!(!plain_ints_for(None, false, false));
    assert!(plain_ints_for(Some("1"), true, true));
    assert!(!plain_ints_for(Some("0"), true, false));
    assert!(plain_ints_for(Some("unexpected"), true, false));
}

fn native_half_operand_bits(input: u32, abs: bool, neg: bool) -> u16 {
    let mut shader = super::Shader::new(false);
    let c = shader.entry;
    let x = shader.m.i32(input);
    let result = super::native_half_bits(&mut shader.m, c, x, abs, neg);
    shader.m.terminate(c, super::Term::Ret);
    let mut values = Vec::<u32>::new();
    let mut constants = 0;
    dxil_records(&shader.m.write(), |block, code, ops| {
        let read = |i: usize| values[values.len() - ops[i] as usize];
        let bits = match (block, code) {
            (11, 4) => {
                let n = (ops[0] >> 1) as u32;
                if ops[0] & 1 == 0 { n } else { n.wrapping_neg() }
            }
            (12, 1) => {
                constants = values.len();
                return;
            }
            (12, 2) if ops[2] == super::Bin::And as u64 => read(0) & read(1),
            (12, 2) if ops[2] == super::Bin::Xor as u64 => read(0) ^ read(1),
            (12, 3)
                if matches!(
                    ops[2],
                    x if x == super::Cast::Trunc as u64 || x == super::Cast::Bitcast as u64
                ) =>
            {
                read(0)
            }
            (12, 10) => return,
            (12, _) => panic!("unexpected half instruction {code}: {ops:?}"),
            _ => return,
        };
        values.push(bits);
    });
    let super::V::Inst(i) = result else {
        unreachable!()
    };
    values[constants + i as usize] as u16
}

#[test]
fn native_half_modifiers_preserve_special_values_and_nan_payloads() {
    for low in [
        0x0000u16, 0x8000, 0x0001, 0x03ff, 0x7c00, 0xfc00, 0x7d01, 0x7e55, 0xfe55,
    ] {
        for abs in [false, true] {
            for neg in [false, true] {
                let input = 0xa5a5_0000 | u32::from(low);
                let mut expected = low;
                if abs {
                    expected &= 0x7fff;
                }
                if neg {
                    expected ^= 0x8000;
                }
                assert_eq!(native_half_operand_bits(input, abs, neg), expected);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EvalType {
    Half,
    Int(u32),
    Float,
    Other,
}

#[derive(Clone, Copy)]
struct EvalValue {
    bits: u32,
    ty: EvalType,
}

fn half_to_f64(bits: u16) -> f64 {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exp = (bits >> 10) & 0x1f;
    let frac = u32::from(bits & 0x03ff);
    match exp {
        0 if frac == 0 => sign * 0.0,
        0 => sign * f64::from(frac) * 2f64.powi(-24),
        31 if frac == 0 => sign * f64::INFINITY,
        31 => f64::NAN.copysign(sign),
        _ => sign * (1.0 + f64::from(frac) / 1024.0) * 2f64.powi(i32::from(exp) - 15),
    }
}

/// IEEE binary16 round-to-nearest-even directly from binary64. An
/// intermediate f32 would double-round an exact half-way FMA perturbed by a
/// tiny addend; binary64 retains every significant bit near a half boundary.
fn round_half(value: f64) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 48) & 0x8000) as u16;
    let encoded = ((bits >> 52) & 0x7ff) as i32;
    let frac = bits & 0x000f_ffff_ffff_ffff;
    if encoded == 0x7ff {
        return sign | if frac == 0 { 0x7c00 } else { 0x7e00 };
    }
    if encoded == 0 {
        return sign;
    }
    let exp = encoded - 1023;
    if exp > 15 {
        return sign | 0x7c00;
    }
    let significand = frac | 1 << 52;
    let rounded = |shift: u32| -> u64 {
        let base = significand >> shift;
        let rest = significand & ((1 << shift) - 1);
        let halfway = 1 << (shift - 1);
        base + u64::from(rest > halfway || rest == halfway && base & 1 != 0)
    };
    let magnitude = if exp >= -14 {
        let significand = rounded(42);
        (((exp + 15) as u64) << 10).wrapping_add(significand.wrapping_sub(0x400))
    } else if exp >= -25 {
        rounded((28 - exp) as u32)
    } else {
        0
    };
    sign | magnitude as u16
}

#[test]
fn native_half_reference_rounds_every_value_and_midpoint() {
    for bits in 0u16..=0xffff {
        if bits & 0x7c00 == 0x7c00 && bits & 0x03ff != 0 {
            assert!(half_to_f64(bits).is_nan());
            continue;
        }
        assert_eq!(
            round_half(half_to_f64(bits)),
            bits,
            "round-trip {bits:#06x}"
        );
    }
    let next_up = |x: f64| f64::from_bits(x.to_bits() + 1);
    let next_down = |x: f64| f64::from_bits(x.to_bits() - 1);
    for lo in 0u16..0x7bff {
        let hi = lo + 1;
        let midpoint = (half_to_f64(lo) + half_to_f64(hi)) * 0.5;
        let tie = if lo & 1 == 0 { lo } else { hi };
        assert_eq!(round_half(midpoint), tie, "tie after {lo:#06x}");
        assert_eq!(round_half(next_down(midpoint)), lo, "below tie {lo:#06x}");
        assert_eq!(round_half(next_up(midpoint)), hi, "above tie {lo:#06x}");
        assert_eq!(round_half(-midpoint), tie | 0x8000);
    }
    // 65520 is the overflow tie between 65504 (odd) and infinity (even).
    assert_eq!(round_half(65520.0), 0x7c00);
    assert_eq!(round_half(next_down(65520.0)), 0x7bff);
    assert_eq!(round_half(next_up(65520.0)), 0x7c00);
}

fn eval_half_dxil(shader: &super::Shader, result: super::V) -> u16 {
    let mut types = Vec::<EvalType>::new();
    let mut current = EvalType::Other;
    let mut values = Vec::<EvalValue>::new();
    let mut constants = 0;
    dxil_records(&shader.m.write(), |block, code, ops| {
        if block == 17 {
            // NUMENTRY and STRUCT_NAME do not add entries to the type table.
            if code != 1 && code != 19 {
                types.push(match code {
                    10 => EvalType::Half,
                    7 => EvalType::Int(ops[0] as u32),
                    3 => EvalType::Float,
                    _ => EvalType::Other,
                });
            }
            return;
        }
        if block == 11 && code == 1 {
            current = types[ops[0] as usize];
            return;
        }
        let read = |i: usize| values[values.len() - ops[i] as usize];
        let integer = |value: EvalValue, width: u32| {
            if width == 32 {
                value.bits
            } else {
                value.bits & ((1 << width) - 1)
            }
        };
        let half = |value: EvalValue| half_to_f64(value.bits as u16);
        let value = match (block, code) {
            (11, 2 | 3) => EvalValue {
                bits: 0,
                ty: current,
            },
            (11, 4) => {
                let n = (ops[0] >> 1) as u32;
                let bits = if ops[0] & 1 == 0 { n } else { n.wrapping_neg() };
                let ty = current;
                EvalValue {
                    bits: integer(
                        EvalValue { bits, ty },
                        match ty {
                            EvalType::Int(w) => w,
                            _ => 32,
                        },
                    ),
                    ty,
                }
            }
            (11, 6) => EvalValue {
                bits: ops[0] as u32,
                ty: current,
            },
            (12, 1) => {
                constants = values.len();
                return;
            }
            (12, 2) => {
                let (a, b) = (read(0), read(1));
                let result_ty = a.ty;
                let bits = match (a.ty, ops[2]) {
                    (EvalType::Half, op) if op == super::Bin::Add as u64 => {
                        u32::from(round_half(half(a) + half(b)))
                    }
                    (EvalType::Half, op) if op == super::Bin::Sub as u64 => {
                        u32::from(round_half(half(a) - half(b)))
                    }
                    (EvalType::Half, op) if op == super::Bin::Mul as u64 => {
                        u32::from(round_half(half(a) * half(b)))
                    }
                    (EvalType::Int(w), op) => {
                        let (a, b) = (integer(a, w), integer(b, w));
                        let r = if op == super::Bin::And as u64 {
                            a & b
                        } else if op == super::Bin::Or as u64 {
                            a | b
                        } else if op == super::Bin::Xor as u64 {
                            a ^ b
                        } else {
                            panic!("unexpected integer binary op {op}")
                        };
                        integer(
                            EvalValue {
                                bits: r,
                                ty: result_ty,
                            },
                            w,
                        )
                    }
                    _ => panic!("unexpected binary op {}: {:?}", ops[2], a.ty),
                };
                EvalValue {
                    bits,
                    ty: result_ty,
                }
            }
            (12, 3) => {
                let source = read(0);
                let ty = types[ops[1] as usize];
                let bits = match (source.ty, ty) {
                    (EvalType::Int(from), EvalType::Int(to)) => integer(source, from.min(to)),
                    (EvalType::Int(16), EvalType::Half) | (EvalType::Half, EvalType::Int(16)) => {
                        source.bits & 0xffff
                    }
                    _ => panic!("unexpected cast {:?} -> {ty:?}", source.ty),
                };
                EvalValue { bits, ty }
            }
            (12, 28) if ops[2] == u64::from(super::pred::EQ) => {
                let (a, b) = (read(0), read(1));
                let bits = match a.ty {
                    EvalType::Int(w) => u32::from(integer(a, w) == integer(b, w)),
                    _ => panic!("unexpected compare {:?}", a.ty),
                };
                EvalValue {
                    bits,
                    ty: EvalType::Int(1),
                }
            }
            (12, 29) => {
                let yes = read(0);
                let chosen = if read(2).bits != 0 { yes } else { read(1) };
                EvalValue {
                    bits: chosen.bits,
                    ty: yes.ty,
                }
            }
            (12, 34) => {
                let opcode = read(4).bits;
                let a = read(5).bits as u16;
                let fa = half_to_f64(a);
                let result = match opcode {
                    7 => {
                        let x = if fa.is_nan() { 0.0 } else { fa.clamp(0.0, 1.0) };
                        if fa == 0.0 { a } else { round_half(x) }
                    }
                    35 | 36 => {
                        let b = read(6).bits as u16;
                        let fb = half_to_f64(b);
                        if fa.is_nan() {
                            b
                        } else if fb.is_nan()
                            || (opcode == 35 && fa >= fb)
                            || (opcode == 36 && fa <= fb)
                        {
                            a
                        } else {
                            b
                        }
                    }
                    46 => {
                        let b = half_to_f64(read(6).bits as u16);
                        let fc = half_to_f64(read(7).bits as u16);
                        round_half(fa * b + fc)
                    }
                    _ => panic!("unexpected DXIL opcode {opcode}"),
                };
                EvalValue {
                    bits: u32::from(result),
                    ty: EvalType::Half,
                }
            }
            (12, 10) => return,
            (12, _) => panic!("unexpected function instruction {code}: {ops:?}"),
            _ => return,
        };
        values.push(value);
    });
    let value = match result {
        super::V::Inst(i) => values[constants + i as usize],
        super::V::Const(i) => values[i as usize],
        _ => unreachable!(),
    };
    value.bits as u16
}

#[test]
fn native_half_min_max_match_reference_on_special_values() {
    let cases = [
        0x0000u16, 0x8000, 0x0001, 0x8001, 0x03ff, 0x83ff, 0x0400, 0x3c00, 0xbc00, 0x7bff, 0xfbff,
        0x7c00, 0xfc00, 0x7e55, 0xfe01,
    ];
    for max in [false, true] {
        for a in cases {
            for b in cases {
                let (fa, fb) = (half_to_f64(a), half_to_f64(b));
                let mut shader = super::Shader::new(false);
                let c = shader.entry;
                let (av, bv) = (shader.m.f16(a), shader.m.f16(b));
                let result = super::native_max_min(&mut shader, c, max, av, bv, false);
                shader.m.terminate(c, super::Term::Ret);
                let actual = eval_half_dxil(&shader, result);
                if fa.is_nan() && fb.is_nan() {
                    assert!(
                        actual & 0x7c00 == 0x7c00 && actual & 0x03ff != 0,
                        "max={max} {a:#06x} {b:#06x} -> {actual:#06x}"
                    );
                    continue;
                }
                let expected = if fa.is_nan() {
                    b
                } else if fb.is_nan() {
                    a
                } else if a & 0x7fff == 0 && b & 0x7fff == 0 {
                    if max { a & b } else { a | b }
                } else if (max && fa >= fb) || (!max && fa <= fb) {
                    a
                } else {
                    b
                };
                assert_eq!(actual, expected, "max={max} {a:#06x} {b:#06x}");
            }
        }
    }
}

#[test]
fn native_half_half_scaling_would_double_round_subnormals() {
    // The exact product is just below 3 * 2^-24 and first rounds to 0x0003.
    // Scaling that rounded value by 0.5 lands on a tie and produces 0x0002,
    // whereas scaling before the sole rounding stays below the tie (0x0001).
    let exact = half_to_f64(0x0003) * half_to_f64(0x3bff);
    let rounded = round_half(exact);
    assert_eq!(rounded, 0x0003);
    assert_eq!(round_half(exact * 0.5), 0x0001);
    let mut shader = super::Shader::new(false);
    let c = shader.entry;
    let x = shader.m.f16(rounded);
    let result = super::native_half_result(&mut shader, c, x, 3, false);
    shader.m.terminate(c, super::Term::Ret);
    assert_eq!(eval_half_dxil(&shader, result), 0x0002);
}

#[test]
fn native_half_output_modifiers_match_one_f64_rounding() {
    let cases = [
        0x0000u16, 0x8000, 0x0001, 0x0002, 0x0003, 0x01ff, 0x03fe, 0x03ff, 0x0400, 0x3555, 0x3800,
        0x3c00, 0xbc00, 0x7bfe, 0x7bff, 0xfbff, 0x7c00, 0xfc00,
    ];
    for input in cases {
        for omod in [0u8, 1, 2] {
            for clamp in [false, true] {
                let scale = [1.0, 2.0, 4.0][usize::from(omod)];
                let mut exact = half_to_f64(input) * scale;
                if clamp && exact != 0.0 {
                    exact = exact.clamp(0.0, 1.0);
                }
                let expected = round_half(exact);
                let mut shader = super::Shader::new(false);
                let c = shader.entry;
                let x = shader.m.f16(input);
                let result = super::native_half_result(&mut shader, c, x, omod, clamp);
                shader.m.terminate(c, super::Term::Ret);
                assert_eq!(
                    eval_half_dxil(&shader, result),
                    expected,
                    "{input:#06x} omod={omod} clamp={clamp}"
                );
            }
        }
    }
}

#[test]
fn native_half_fma_matches_f64_reference_on_rounding_edges() {
    // 1.5 * (1 + 2^-10) is exactly half-way between 0x3e01 and 0x3e02.
    // One minimum subnormal below that tie must round down, not tie to even.
    let perturbed_tie = half_to_f64(0x3e00) * half_to_f64(0x3c01) + half_to_f64(0x8001);
    assert_eq!(round_half(perturbed_tie), 0x3e01);

    let cases = [
        0x0001u16, 0x8001, 0x0003, 0x03ff, 0x3bff, 0x3c00, 0x3c01, 0x3e00, 0xbc00, 0x7bff,
    ];
    for a in cases {
        for b in cases {
            for acc in cases {
                let expected = round_half(half_to_f64(a) * half_to_f64(b) + half_to_f64(acc));
                let mut shader = super::Shader::new(false);
                let c = shader.entry;
                let (av, bv, cv) = (shader.m.f16(a), shader.m.f16(b), shader.m.f16(acc));
                let result = super::native_fmad(&mut shader, c, av, bv, cv);
                shader.m.terminate(c, super::Term::Ret);
                assert_eq!(
                    eval_half_dxil(&shader, result),
                    expected,
                    "{a:#06x} {b:#06x} {acc:#06x}"
                );
            }
        }
    }
}

// Evaluate the short, straight-line expressions emitted by the two helpers
// below. LLVM operand IDs count back from the next value. Keep raw bits so
// sign, NaN payload and the two zeros are observable without a GPU.
fn scalar_bits(build: impl FnOnce(&mut super::Shader, usize) -> super::V) -> u32 {
    let mut shader = super::Shader::new(false);
    let c = shader.entry;
    let result = build(&mut shader, c);
    shader.m.terminate(c, super::Term::Ret);
    let mut values = Vec::<u32>::new();
    let mut constants = 0;
    dxil_records(&shader.m.write(), |block, code, ops| {
        let read = |i: usize| values[values.len() - ops[i] as usize];
        let f = |i| f32::from_bits(read(i));
        let bits = match (block, code) {
            (11, 4) => {
                let n = (ops[0] >> 1) as u32;
                if ops[0] & 1 == 0 { n } else { n.wrapping_neg() }
            }
            (11, 6) => ops[0] as u32,
            (12, 1) => {
                constants = values.len();
                return;
            }
            (12, 2) if ops[2] == super::Bin::Sub as u64 => (f(0) - f(1)).to_bits(),
            (12, 2) if ops[2] == super::Bin::Add as u64 => (f(0) + f(1)).to_bits(),
            (12, 3) if ops[2] == super::Cast::Bitcast as u64 => read(0),
            (12, 28) if ops[2] == u64::from(super::pred::OLE) => u32::from(f(0) <= f(1)),
            (12, 28) if ops[2] == u64::from(super::pred::OGE) => u32::from(f(0) >= f(1)),
            (12, 29) => read(usize::from(read(2) == 0)),
            (12, 34) if read(4) == 27 => f(5).floor().to_bits(),
            (12, 10) => return,
            (12, _) => panic!("unexpected scalar instruction {code}: {ops:?}"),
            _ => return,
        };
        values.push(bits);
    });
    match result {
        super::V::Inst(i) => values[constants + i as usize],
        super::V::Const(i) => values[i as usize],
        _ => unreachable!(),
    }
}

#[test]
fn ray_start_clamps_before_validation_and_preserves_nan_bits() {
    for x in [
        f32::NEG_INFINITY,
        -3.0,
        -0.0,
        0.0,
        0.25,
        f32::INFINITY,
        f32::from_bits(0xff80_0123),
        f32::from_bits(0x7fc0_1234),
    ] {
        let bits = scalar_bits(|s, c| {
            let input = s.m.i32(x.to_bits());
            super::rayquery::clamp_tmin(s, c, input)
        });
        assert_eq!(bits, if x <= 0.0 { 0 } else { x.to_bits() });
        let start = f32::from_bits(bits);
        assert!(start.is_nan() || start > -1.0);
        assert_eq!(start <= 0.0, x <= 0.0);
    }
}

#[test]
fn round_rpi_handles_both_sides_of_ties_and_large_odd_integers() {
    for x in [
        -8_388_609.0f32,
        -1.5,
        -0.5,
        0.5,
        1.5,
        8_388_609.0,
        16_777_215.0,
    ] {
        for a in [x.next_down(), x, x.next_up()] {
            let bits = scalar_bits(|s, c| {
                let input = s.m.f32(a.to_bits());
                super::round_rpi(s, c, input)
            });
            assert_eq!(
                f32::from_bits(bits) as i32,
                (f64::from(a) + 0.5).floor() as i32,
                "{a}"
            );
        }
    }
}

#[test]
fn move_and_select_modifiers_match_integer_masks() {
    // v_mov_b32 v0, -abs(v1) must clear the sign before flipping it.
    let [lo, hi] = vop3(0x181, 0, 257, 0, 0);
    let mov = emit_image_load_cs(&[lo | 1 << 8, hi | 1 << 29]);
    let [a0, a1] = vop3(0x11b, 6, 257, 255, 0);
    let [x0, x1] = vop3(0x11d, 0, 262, 255, 0);
    let masks = emit_image_load_cs(&[a0, a1, 0x7fff_ffff, x0, x1, 0x8000_0000]);
    assert!(mov == masks, "modified move differs from AND then XOR");

    // v_cndmask_b32 v0, -v1, abs(v2), vcc. The mask is a separate operand.
    let cmp = 0x7c00_0000 | 0xc2 << 17 | 3 << 9 | 128;
    let [lo, hi] = vop3(0x101, 0, 257, 258, 106);
    let selected = emit_image_load_cs(&[cmp, lo | 2 << 8, hi | 1 << 29]);
    let [x0, x1] = vop3(0x11d, 6, 257, 255, 0);
    let [a0, a1] = vop3(0x11b, 7, 258, 255, 0);
    let masks = emit_image_load_cs(&[
        cmp,
        x0,
        x1,
        0x8000_0000,
        a0,
        a1,
        0x7fff_ffff,
        vop2(1, 0, 7, 262),
    ]);
    assert!(
        selected == masks,
        "select modified the wrong arm or used float arithmetic"
    );
}

#[test]
fn modifiers_follow_sdwa_and_dpp_and_keep_output_clamp() {
    // v_mov_b32 v0, -v1 with either SDWA (high word) or DPP (quad permutation).
    // The same selection followed by a separate XOR must give the same DXIL.
    for (src, ext) in [
        (0xf9, 5 << 16 | 6 << 8 | 1),
        (0xfa, 0xff00_0000 | 0xb1 << 8 | 1),
    ] {
        let mov = emit_image_load_cs(&[vop1(1, 0, src), ext | 1 << 20]);
        let [x0, x1] = vop3(0x11d, 0, 262, 255, 0);
        let masks = emit_image_load_cs(&[vop1(1, 6, src), ext, x0, x1, 0x8000_0000]);
        assert!(mov == masks, "wrong modifier order on src0 {src:#x}");
    }

    let cmp = 0x7c00_0000 | 0xc2 << 17 | 3 << 9 | 128;
    let [lo, hi] = vop3(0x101, 0, 257, 258, 106);
    let clamped = emit_image_load_cs(&[cmp, lo | 1 << 15, hi | 1 << 29]);
    assert!(dxil_names(&clamped).iter().any(|n| n == "dx.op.unary.f32"));
}

#[test]
fn array_lod_reads_only_spatial_vgprs() {
    use crate::gfx10::{Fields, Operand};

    let mut validator = Validator::default_path().map(|path| Validator::load(Some(&path)).unwrap());
    for (dim, a16, count) in [(4, false, 1), (5, false, 2), (4, true, 1), (5, true, 1)] {
        // End exactly at v255. A phantom array slice would make IR
        // construction reject the query before the emitter can see it.
        let first = (256_u16 - u16::from(count)) as u8;
        let mut body: Vec<_> = (12..16).map(|s| s_mov_b32(s, 128)).collect();
        for i in 0..count {
            body.push(vop1(0x001, first + i, u16::from(i)));
        }
        body.extend([
            0x3c << 26 | 0x60 << 18 | 1 << 8 | dim << 3,
            u32::from(a16) << 30 | 3 << 21 | 4 << 16 | u32::from(first),
        ]);
        let mut native = image_program(&body);
        native.vgprs = 256;
        native.stage = HwStage::Ps;
        native.io = StageIo::Ps {
            inputs: vec![],
            input_addr: 0,
            db_shader_control: 0,
            cb_shader_mask: 0,
            patches: vec![],
        };
        let p = ir::build(&native.code, false, native.vgprs).unwrap();
        let lod = p.blocks[0]
            .insts
            .iter()
            .find(|i| i.name() == "image_get_lod")
            .unwrap();
        let Fields::Image { addr, .. } = &lod.fields else {
            unreachable!()
        };
        assert!(matches!(addr.as_slice(), [Operand::Vector { reg, dwords }]
            if *reg == first && *dwords == count));
        let mut dxil = emit_program(&native, &p);
        assert!(
            dxil_names(&dxil)
                .iter()
                .any(|n| n == "dx.op.calculateLOD.f32")
        );
        if let Some(v) = &mut validator {
            v.validate(&mut dxil).expect("array LOD DXIL");
        }
    }
}
