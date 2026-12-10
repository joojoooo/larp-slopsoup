//! Opt-in legacy multiply optimization for shaders with finite input data.
//! Adapted from ReVictory-RDNA3 9a7d042e and deccb2f5.

use super::{Bin, Cast, Const, Module, Op, TypeDef, V, pred};

impl Module {
    /// The bits of a 32-bit float that is a constant, given as one or as a
    /// cast of an integer constant.
    fn float_k(&self, v: V) -> Option<f32> {
        let (v, cast) = match v {
            V::Inst(i) => match self.insts[i as usize].op {
                Op::Cast(Cast::Bitcast, x) => (x, true),
                _ => return None,
            },
            _ => (v, false),
        };
        let V::Const(i) = v else { return None };
        match &self.consts[i as usize].1 {
            Const::Float(bits) if !cast => Some(f32::from_bits(*bits)),
            Const::Int(_) if cast => {
                let (bits, x) = self.int_k(v)?;
                (bits == 32).then_some(f32::from_bits(x as u32))
            }
            _ => None,
        }
    }

    /// For a float that is a number and not an infinity whatever the program
    /// reads: a power of two its magnitude does not pass.
    fn bounded(&self, v: V, depth: u32) -> Option<f32> {
        self.bounded_in(v, depth, false)
    }

    /// [`Module::bounded`]; `joins`: through joins (a register's join is of
    /// integers, read as a float by a cast).
    fn bounded_in(&self, v: V, depth: u32, joins: bool) -> Option<f32> {
        if let Some(k) = self.float_k(v) {
            return k.is_finite().then(|| k.abs().max(1e-30).log2().ceil());
        }
        let V::Inst(i) = v else { return None };
        let depth = depth.checked_sub(1)?;
        let of = |v: V| self.bounded_in(v, depth, joins);
        if joins && !matches!(self.types[self.type_of(v).0 as usize], TypeDef::Float) {
            // An integer register: only as the bits of a float it holds.
            return match &self.insts[i as usize].op {
                Op::Phi(incoming) if !incoming.is_empty() => {
                    let mut most = f32::MIN;
                    for &(x, _) in incoming {
                        most = most.max(of(x)?);
                    }
                    Some(most)
                }
                Op::Cast(Cast::Bitcast, x) if matches!(self.types[self.type_of(*x).0 as usize], TypeDef::Float) => of(*x),
                Op::Select(_, a, b) => Some(of(*a)?.max(of(*b)?)),
                _ => None,
            };
        }
        if joins {
            match &self.insts[i as usize].op {
                Op::Phi(incoming) if !incoming.is_empty() => {
                    let mut most = f32::MIN;
                    for &(x, _) in incoming {
                        most = most.max(of(x)?);
                    }
                    return Some(most);
                }
                Op::Cast(Cast::Bitcast, x) => {
                    // A float kept in an integer register, or such a register read.
                    if let Some(b) = of(*x) {
                        return Some(b);
                    }
                }
                _ => {}
            }
        }
        // (A power that overflows, or might with rounding, is no bound.)
        let held = |b: f32| (b < 126.0).then_some(b);
        match &self.insts[i as usize].op {
            Op::Cast(Cast::UiToFp | Cast::SiToFp, x) => {
                let TypeDef::Int(bits) = self.types[self.type_of(*x).0 as usize] else { return None };
                let limit = if matches!(self.types[self.type_of(v).0 as usize], TypeDef::Half) { 16 } else { 126 };
                (bits < limit).then_some(bits as f32)
            }
            Op::Cast(Cast::Bitcast, x) => match *x {
                V::Inst(j) => match self.insts[j as usize].op {
                    Op::Cast(Cast::Bitcast, y) if self.type_of(y) == self.type_of(v) => of(y),
                    _ => None,
                },
                _ => None,
            },
            Op::Bin(Bin::Mul, a, b) => held(of(*a)? + of(*b)?),
            Op::Bin(Bin::Add | Bin::Sub, a, b) => held(of(*a)?.max(of(*b)?) + 1.0),
            Op::Select(_, a, b) => Some(of(*a)?.max(of(*b)?)),
            Op::Call(_, args) => {
                let (_, code) = self.int_k(*args.first()?)?;
                match (code, &args[1..]) {
                    // Saturated, a fraction, a cosine or sine (of a number).
                    (7, [_]) => Some(0.0),
                    (6, [x]) => of(*x),
                    (22 | 12 | 13, [x]) => of(*x).map(|_| 0.0),
                    (26..=29, [x]) => held(of(*x)? + 1.0),
                    // Of two numbers; or one of them the other way round: the
                    // minimum (36) of a constant and a maximum of another.
                    (35 | 36, [a, b]) => match (of(*a), of(*b)) {
                        (Some(x), Some(y)) => Some(x.max(y)),
                        _ => {
                            let other = if code == 35 { 36 } else { 35 };
                            let (inner, k) = if self.float_k(*b).is_some() { (*a, *b) } else { (*b, *a) };
                            let k = self.float_k(k).and_then(|_| of(k))?;
                            let V::Inst(j) = inner else { return None };
                            let Op::Call(_, inner) = &self.insts[j as usize].op else { return None };
                            let (_, code) = self.int_k(*inner.first()?)?;
                            let low = inner[1..].iter().find(|x| self.float_k(**x).is_some())?;
                            (code == other).then_some(())?;
                            Some(k.max(of(*low)?))
                        }
                    },
                    (46, [a, b, c]) => held((of(*a)? + of(*b)?).max(of(*c)?) + 1.0),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// A legacy product's select ([`Module::legacy`]),
    /// `select(a == 0 || b == 0, 0, a * b)`, now that every join is known:
    /// the product where both factors are finite, a test of `a` alone where
    /// `a` is (if `a` is 0 the product is 0 whatever `b` is; if not, `a * b`
    /// is the legacy product, an infinity or no number of `b` included), and
    /// likewise of `b`. Use bounded values and the opt-in assumption in
    /// [`Module::finite_data`].
    pub(super) fn legacy_product(&mut self, i: u32, changed: &mut bool) -> Option<V> {
        let Op::Select(cond, zero, m) = self.insts[i as usize].op else { return None };
        if self.float_k(zero) != Some(0.0) {
            return None;
        }
        let V::Inst(mi) = m else { return None };
        let Op::Bin(Bin::Mul, a, b) = self.insts[mi as usize].op else { return None };
        let test_of = |s: &Self, c: V, x: V| match c {
            V::Inst(ci) => matches!(s.insts[ci as usize].op,
                Op::Cmp(p, y, k) if p == pred::OEQ && y == x && s.float_k(k) == Some(0.0)),
            _ => false,
        };
        // (Only the form the lowering makes, or one test left of it.)
        let (ta, tb) = match cond {
            V::Inst(ci) => match self.insts[ci as usize].op {
                Op::Bin(Bin::Or, x, y) if test_of(self, x, a) && test_of(self, y, b) => (Some(x), Some(y)),
                _ if test_of(self, cond, a) => (Some(cond), None),
                _ if test_of(self, cond, b) => (None, Some(cond)),
                _ => return None,
            },
            _ => return None,
        };
        if self.nonfinite_cache.is_none() {
            self.nonfinite_cache = Some(self.nonfinite());
        }
        let nf = self.nonfinite_cache.as_deref().unwrap_or(&[]);
        let finite = |x: V| self.bounded_late(x) || self.finite_data(x, nf);
        let (fa, fb) = (finite(a), finite(b));
        if fa && fb {
            #[cfg(test)]
            LEGACY_DROPPED.set(LEGACY_DROPPED.get() + 1);
            return Some(m);
        }
        let keep = match (fa, fb, ta, tb) {
            (true, _, Some(t), Some(_)) => t,
            (_, true, Some(_), Some(t)) => t,
            _ => return None,
        };
        self.insts[i as usize].op = Op::Select(keep, zero, m);
        *changed = true;
        None
    }

    /// [`Module::bounded`], through joins whose values are all bounded (none
    /// of a loop: a join met again on the way is no bound).
    fn bounded_late(&self, v: V) -> bool {
        self.bounded_in(v, 12, true).is_some()
    }

    /// Whether the 32-bit value `v` (a float, or an integer whose bits are
    /// read as one) is a number and not an infinity when everything the
    /// program reads is: what memory, constants and inputs hold, and what
    /// other lanes send, is taken to be finite, and so are sums and products
    /// of finite values (no overflow). Only what the program makes itself can
    /// be an infinity or no number: a quotient, a reciprocal square root, a
    /// logarithm or a square root of what may be 0 or below, a power, the
    /// registers it keeps in arrays. A saturation and a clamp between two
    /// constants are numbers whatever they are given; a component times the
    /// reciprocal length of its vector is taken to be one (no underflow: the
    /// length is 0 only where the component is, and the legacy product is 0).
    /// 16-bit arithmetic is as finite as what it is given (no overflow).
    /// (`LARP_LEGACY_MUL=data`, an approximation; [`Module::bounded`] is
    /// the exact test.) `nonfinite`: [`Module::nonfinite`].
    fn finite_data(&self, v: V, nonfinite: &[bool]) -> bool {
        match v {
            V::Inst(i) => !nonfinite.get(i as usize).copied().unwrap_or(true),
            V::Const(_) => self.const_finite(v),
            _ => false,
        }
    }

    /// A constant's value, or its bits read as a float, is finite.
    fn const_finite(&self, v: V) -> bool {
        if let Some(k) = self.float_k(v) {
            return k.is_finite();
        }
        if let V::Const(i) = v && let Const::Half(bits) = self.consts[i as usize].1 {
            return bits & 0x7c00 != 0x7c00;
        }
        self.int_k(v).is_some_and(|(bits, x)| {
            let half_finite = |x: u64| x & 0x7c00 != 0x7c00;
            match bits {
                16 => half_finite(x),
                32 => f32::from_bits(x as u32).is_finite() && half_finite(x) && half_finite(x >> 16),
                0..=15 => true,
                _ => false,
            }
        })
    }

    /// Per instruction: whether its value may be an infinity or no number in
    /// [`Module::finite_data`]'s sense. Taken to be finite at first, then
    /// marked where an operand or the operation itself may not be, until
    /// nothing changes (so a loop's join stays finite only if each step is).
    /// Joins must be complete.
    fn nonfinite(&self) -> Vec<bool> {
        let mut nf = vec![false; self.insts.len()];
        loop {
            let mut changed = false;
            for i in 0..self.insts.len() {
                if !nf[i] && self.may_be_nonfinite(i, &nf) {
                    nf[i] = true;
                    changed = true;
                }
            }
            if !changed {
                return nf;
            }
        }
    }

    fn may_be_nonfinite(&self, i: usize, nf: &[bool]) -> bool {
        let inst = &self.insts[i];
        let float = matches!(self.types[inst.ty.0 as usize], TypeDef::Float | TypeDef::Half | TypeDef::Double);
        let bad = |x: V| !self.finite_data(x, nf);
        match &inst.op {
            Op::Cast(Cast::Bitcast, x) => bad(*x),
            // Narrow floats can overflow, and integer conversions can
            // rearrange exponent bits.
            Op::Cast(Cast::UiToFp | Cast::SiToFp, _) => {
                matches!(self.types[inst.ty.0 as usize], TypeDef::Half)
            }
            Op::Cast(Cast::FpExt, x) => bad(*x),
            Op::Cast(_, _) => true,
            Op::Bin(Bin::SDiv | Bin::UDiv, a, b) if float => {
                // (A quotient by a constant that is not zero, or by a value
                // kept above 0, of a number.)
                let by = self.float_k(*b).is_some_and(|k| k != 0.0 && k.is_finite())
                    || self.floor(*b, nf).is_some_and(|f| f > 0.0);
                !by || bad(*a)
            }
            Op::Bin(Bin::Add | Bin::Sub | Bin::Mul, a, b) if float => bad(*a) || bad(*b),
            Op::Bin(_, _, _) if float => true,
            // Bits of a finite float taken with a mask: clearing bits never
            // makes the exponent all ones, and nor does setting or flipping
            // bits outside it (a sign, a mantissa); a mask that sets or flips
            // exponent bits, or two values joined by `|` or `^`, may (an
            // infinity built as `x | 0x7F800000`).
            Op::Bin(Bin::And, a, b) => match (self.int_k(*a), self.int_k(*b)) {
                (_, Some(_)) => bad(*a),
                (Some(_), _) => bad(*b),
                _ => bad(*a) && bad(*b),
            },
            Op::Bin(Bin::Or | Bin::Xor, a, b) => match (self.int_k(*a), self.int_k(*b)) {
                (_, Some((_, k))) => k & EXPONENTS != 0 || bad(*a),
                (Some((_, k)), _) => k & EXPONENTS != 0 || bad(*b),
                _ => true,
            },
            // Other integer arithmetic (shifts, sums: an exponent built as
            // `(e + 127) << 23`, a half's bits made from a float's) may give
            // any bits.
            Op::Bin(_, _, _) => true,
            // A legacy product of a component and the reciprocal length of
            // its vector (a normalisation): the length is 0 only where every
            // component is (no underflow), and then the product is 0.
            Op::Select(_, _, m) if self.legacy.contains(&(i as u32)) && self.normalised(*m, nf) => false,
            Op::Select(_, a, b) => bad(*a) || bad(*b),
            Op::Phi(incoming) => incoming.is_empty() || incoming.iter().any(|&(x, _)| bad(x)),
            Op::Extract(x, _) => {
                let read = match *x {
                    V::Inst(j) => matches!(&self.insts[j as usize].op, Op::Call(_, args)
                        if args.first().and_then(|a| self.int_k(*a)).is_some_and(|(_, code)| reads_data(code))),
                    _ => false,
                };
                !read
            }
            Op::Call(_, args) => {
                let Some((_, code)) = args.first().and_then(|a| self.int_k(*a)) else { return true };
                match (code, &args[1..]) {
                    // Inputs and values of other lanes.
                    (4 | 137 | 89 | 90 | 91, _) => false,
                    (117 | 118 | 122 | 123, [x, ..]) => bad(*x),
                    // A saturation is a number whatever it is given (no number
                    // gives 0), and so is a clamp between two constants.
                    (7, [_]) => false,
                    (35 | 36, [_, _]) if self.bounded(V::Inst(i as u32), 2).is_some() => false,
                    // Absolute value, fraction, roundings, cosine and sine.
                    (6 | 22 | 26..=29 | 12 | 13, [x]) => bad(*x),
                    (35 | 36, [a, b]) => bad(*a) || bad(*b),
                    (46, [a, b, c]) => bad(*a) || bad(*b) || bad(*c),
                    // A square root of a value not below 0; a reciprocal
                    // square root and a logarithm of one kept above 0
                    // (`rsqrt(max(x, 1e-6))`, the normalisations).
                    (24, [x]) => !self.floor(*x, nf).is_some_and(|f| f >= 0.0),
                    (23 | 25, [x]) => !self.floor(*x, nf).is_some_and(|f| f > 0.0),
                    // A 16-bit float made and widened again (the 16-bit
                    // arithmetic): as finite as what it was made of, the bits
                    // of halves read from memory being data.
                    (130 | 131, [x]) => bad(*x),
                    _ => true,
                }
            }
            // Registers kept in arrays, atomics' old values.
            _ => true,
        }
    }

    /// `m` is `c × rsqrt(s)` with `c` finite and `s` a sum of squares of
    /// finite values, `c²` among them.
    fn normalised(&self, m: V, nf: &[bool]) -> bool {
        let V::Inst(mi) = m else { return false };
        let Op::Bin(Bin::Mul, p, q) = self.insts[mi as usize].op else { return false };
        let rsqrt_of = |x: V| match x {
            V::Inst(j) => match &self.insts[j as usize].op {
                Op::Call(_, args) if args.len() == 2 && self.int_k(args[0]).is_some_and(|k| k.1 == 25) => Some(args[1]),
                _ => None,
            },
            _ => None,
        };
        let (c, s) = match (rsqrt_of(p), rsqrt_of(q)) {
            (_, Some(s)) => (p, s),
            (Some(s), _) => (q, s),
            _ => return false,
        };
        if !self.finite_data(c, nf) {
            return false;
        }
        let mut squares = Vec::new();
        self.sum_of_squares(s, nf, &mut squares, 8) && squares.contains(&self.strip(c))
    }

    /// A float through casts there and back.
    fn strip(&self, mut v: V) -> V {
        while let V::Inst(i) = v {
            match self.insts[i as usize].op {
                Op::Cast(Cast::Bitcast, x) => v = x,
                _ => break,
            }
        }
        v
    }

    /// Whether `s` is a sum of squares of finite values (and finite constants
    /// not below 0); the values squared go to `out`.
    fn sum_of_squares(&self, s: V, nf: &[bool], out: &mut Vec<V>, depth: u32) -> bool {
        if let Some(k) = self.float_k(s) {
            return k.is_finite() && k >= 0.0;
        }
        let Some(depth) = depth.checked_sub(1) else { return false };
        let V::Inst(i) = self.strip(s) else { return false };
        let square = |u: V, out: &mut Vec<V>| {
            out.push(self.strip(u));
            self.finite_data(u, nf)
        };
        match &self.insts[i as usize].op {
            Op::Bin(Bin::Mul, a, b) if self.strip(*a) == self.strip(*b) => square(*a, out),
            Op::Bin(Bin::Add, a, b) => {
                self.sum_of_squares(*a, nf, out, depth) && self.sum_of_squares(*b, nf, out, depth)
            }
            Op::Call(_, args)
                if args.len() == 4 && self.int_k(args[0]).is_some_and(|k| k.1 == 46) && self.strip(args[1]) == self.strip(args[2]) =>
            {
                square(args[1], out) && self.sum_of_squares(args[3], nf, out, depth)
            }
            _ => false,
        }
    }

    /// For a finite float ([`Module::finite_data`]'s sense): a value it is
    /// never below. A maximum with a constant, an absolute value, a
    /// saturation, a square, a sum of squares.
    fn floor(&self, v: V, nf: &[bool]) -> Option<f32> {
        if let Some(k) = self.float_k(v) {
            return k.is_finite().then_some(k);
        }
        let V::Inst(i) = v else { return None };
        let finite = |x: V| self.finite_data(x, nf);
        match &self.insts[i as usize].op {
            Op::Cast(Cast::Bitcast, x) => self.floor(*x, nf),
            Op::Bin(Bin::Mul, a, b) if self.strip(*a) == self.strip(*b) => finite(*a).then_some(0.0),
            Op::Call(_, args) => {
                let (_, code) = self.int_k(*args.first()?)?;
                match (code, &args[1..]) {
                    (35, [a, b]) => {
                        let (k, x) = match (self.float_k(*a), self.float_k(*b)) {
                            (Some(k), _) => (k, *b),
                            (_, Some(k)) => (k, *a),
                            _ => return None,
                        };
                        (k.is_finite() && finite(x)).then_some(k)
                    }
                    (6 | 7, [x]) => finite(*x).then_some(0.0),
                    (46, [a, b, c]) if self.strip(*a) == self.strip(*b) => {
                        (finite(*a) && self.floor(*c, nf).is_some_and(|f| f >= 0.0)).then_some(0.0)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

#[cfg(test)]
thread_local! {
    /// Legacy products whose tests the clean-up dropped, on this thread (tests).
    pub(crate) static LEGACY_DROPPED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Whether `dx.op` `code` reads memory or constants (its result's fields are
/// data, [`Module::finite_data`]).
fn reads_data(code: u64) -> bool {
    matches!(code, 59 | 60..=66 | 68 | 73 | 74 | 116 | 139)
}

/// The exponent bits of a 32-bit float and of the halves a 32-bit word or a
/// 16-bit value holds: a mask that sets or flips any of them may make an
/// infinity or no number ([`Module::nonfinite`]).
const EXPONENTS: u64 = 0x7F80_7C00;
