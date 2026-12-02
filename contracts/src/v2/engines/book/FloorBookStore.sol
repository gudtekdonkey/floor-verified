// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IFloorAmm} from "../../../interfaces/IFloorAmm.sol";
import {FloorBookStorage as S} from "../../storage/FloorBookStorage.sol";
import {FloorBookWalk as W} from "./FloorBookWalk.sol";
import {BANDS_MAX as BANDS} from "../../FloorBandsV2.sol";
import {FloorSupplyV2 as Sup} from "../../math/FloorSupplyV2.sol";
import {TradeAfter} from "../IFloorTradeEngines.sol";
import {FloorSqrtV2 as Q} from "../../math/FloorSqrtV2.sol";







library FloorBookStore {
    uint256 private constant M64 = type(uint64).max;
    uint256 private constant M128 = type(uint128).max;
    uint256 private constant TOKEN_SCALE = 1e12;


    uint256 internal constant REC = 0x20;

    uint256 internal constant T_KIND = 0;
    uint256 internal constant T_FEE = 2;
    uint256 internal constant T_FEE_START = 3;
    uint256 internal constant T_SQRT_FEE = 4;
    uint256 internal constant T_THETA = 5;
    uint256 internal constant T_PSI = 8;
    uint256 internal constant T_MS_CAP = 11;
    uint256 internal constant T_WORDS = 17;

    function load(S.LaunchV2 storage L) internal view returns (W.Book memory b) {
        b.sqrtP = L.sqrtP;
        b.sqrtF = L.sqrtF;
        b.sqrtLMax = L.sqrtLMax;
        b.floor = L.f;
        uint256 nb = L.nBands;
        b.nBands = nb;
        b.nC = L.nC;

        if (nb > W.BANDS_MAX) nb = W.BANDS_MAX;
        unpack(slotOf(L.bandMoney), ptrOf(b.bandMoney), 0x20, 128, nb);
        unpack(slotOf(L.bandF), ptrOf(b.bandF), 0x20, 128, nb);
        unpack(slotOf(L.bandFClaim), ptrOf(b.bandFClaim), 0x20, 128, nb);
        b.ckAtF = L.ckAtF;
        b.ckFloorTokens = L.ckFloorTokens;

        S.KPotV2 storage kp = L.kpot;
        b.kAtF = kp.kAtF;
        b.kFloorTokens = kp.kFloorTokens;
        b.kpot = kp.on;
        b.kKept = kp.kKept;
        b.feePpm = L.feePpm;
        b.feeStartPpm = L.feeStartPpm;
        b.sqrtFeeA = L.sqrtFeeA;
        b.sqrtFeeB = L.sqrtFeeB;
        b.graduated = L.graduated != 0;
        uint256 n = L.nRanges;
        b.nRanges = n;
        b.ranges = _ranges(L, n);
        b.floorTokens = L.floorTokens;
        unpack(slotOf(L.bandTokens), ptrOf(b.bandTokens), 0x20, 64, nb);
        unpack(slotOf(L.bandEdge), ptrOf(b.bandEdge), 0x20, 128, nb + 1);
    }


    function _ranges(S.LaunchV2 storage L, uint256 n) private view returns (W.Range[] memory rs) {
        if (n > 48) panic(0x32);
        uint256 rs0;
        assembly ("memory-safe") {
            rs := mload(0x40)
            mstore(rs, n)
            rs0 := add(rs, add(0x20, shl(5, n)))
            mstore(0x40, add(rs0, mul(0xe0, n)))
            for { let i := 0 } lt(i, n) { i := add(i, 1) } { mstore(add(rs, shl(5, add(i, 1))), add(rs0, mul(0xe0, i))) }
        }




        address a = L.data;
        if (a != address(0)) {
            uint256 end = Q.SQRT_TAIL_END;
            uint256 sold = slotOf(L.rngAskLeft);
            assembly ("memory-safe") {
                let m := 0xffffffffffffffffffffffffffffffff
                let s := add(rs0, mul(0xc0, n))
                let e := add(rs0, mul(0xe0, n))

                extcodecopy(a, s, 1, add(shl(5, n), 0x40))
                let w := 0
                let k := 0
                for { let r := rs0 } lt(r, e) { r := add(r, 0xe0) } {
                    let x := mload(s)
                    s := add(s, 0x20)
                    let t := shr(128, x)
                    mstore(r, and(x, m))
                    mstore(add(r, 0x20), and(mload(s), m))
                    mstore(add(r, 0x40), t)
                    if iszero(and(k, 3)) {
                        w := sload(sold)
                        sold := add(sold, 1)
                    }
                    mstore(add(r, 0x60), sub(t, and(w, 0xffffffffffffffff)))
                    w := shr(64, w)
                    k := add(k, 1)
                }
                if n { mstore(sub(e, 0xc0), end) }
            }
            unpackM(rs0 + 0xe0 * n, rs0 + 0xc0, 0xe0, 8, n);
        } else {
            unpack(slotOf(L.rngSqrtA), rs0, 0xe0, 128, n);
            unpack(slotOf(L.rngSqrtB), rs0 + 0x20, 0xe0, 128, n);
            unpack(slotOf(L.rngTokens), rs0 + 0x40, 0xe0, 64, n);
            unpack(slotOf(L.rngAskLeft), rs0 + 0x60, 0xe0, 64, n);
            unpack(slotOf(L.rngKind), rs0 + 0xc0, 0xe0, 8, n);
        }
        unpack(slotOf(L.rngBack), rs0 + 0x80, 0xe0, 64, n);
        unpack(slotOf(L.rngPlace), rs0 + 0xa0, 0xe0, 128, n);
    }







    function deployData(S.LaunchV2 storage L, W.Book memory b) internal {
        _deployData(L, b, 0);
    }





    function deployData(S.LaunchV2 storage L, W.Book memory b, uint256 x) internal {
        _deployData(L, b, x);
    }

    function _deployData(S.LaunchV2 storage L, W.Book memory b, uint256 x) private {
        uint256 n = L.nRanges;
        if (n > 48) panic(0x32);
        uint256 len = 1 + n * REC + (T_WORDS << 5);
        bytes memory init = new bytes(10 + len);
        uint256 p;
        assembly ("memory-safe") {
            p := add(init, 0x20)

            mstore(p, or(shl(248, 0x61), or(shl(232, len), shl(176, 0x80600a3d393df3))))
            p := add(p, 11)
        }
        W.Range[] memory rs = b.ranges;
        if (rs.length < n) panic(0x32);
        for (uint256 i; i < n; ++i) {
            W.Range memory r = rs[i];
            uint256 nextA = i + 1 < n ? rs[i + 1].sqrtA : Q.SQRT_TAIL_END;
            if (r.sqrtA > M128 || r.tokens > M64 || r.sqrtB != nextA) panic(0x01);
            uint256 w = r.sqrtA | (r.tokens << 128);
            uint256 q = p + i * REC;
            assembly ("memory-safe") {
                mstore(q, w)
            }
        }
        if (x == 0) {
            tail(L, p + n * REC);
        } else {
            _tailFrom(L, rs, n, x, p + n * REC);
        }
        address a;
        assembly ("memory-safe") {
            a := create2(0, add(init, 0x20), mload(init), L.slot)
        }
        if (a == address(0) || a.code.length != len) panic(0x01);
        L.data = a;
    }


    function rec(S.LaunchV2 storage L, uint256 i) internal view returns (uint256 sqrtA, uint256 sqrtB, uint256 tokens) {
        address a = L.data;
        if (a == address(0)) return (L.rngSqrtA[i], L.rngSqrtB[i], L.rngTokens[i]);
        if (i >= 48) panic(0x32);
        uint256 n = L.nRanges;
        uint256 end = Q.SQRT_TAIL_END;
        assembly ("memory-safe") {

            let m := mload(0x40)
            extcodecopy(a, m, add(1, mul(i, REC)), shl(1, REC))
            let w := mload(m)
            sqrtA := and(w, 0xffffffffffffffffffffffffffffffff)
            tokens := shr(128, w)
            sqrtB := end
            if lt(add(i, 1), n) { sqrtB := and(mload(add(m, REC)), 0xffffffffffffffffffffffffffffffff) }
        }
    }


    function tail(S.LaunchV2 storage L, uint256 p) internal view {
        p = _words(slotOf(L.rngKind), 2, p);
        p = _words(slotOf(L.feePpm), 1, p);
        p = _words(slotOf(L.feeStartPpm), 2, p);
        p = _words(slotOf(L.rngTheta), 3, p);
        p = _words(slotOf(L.rngPsi), 3, p);
        _words(slotOf(L.rngMsCap), 6, p);
    }



    function _tailFrom(S.LaunchV2 storage L, W.Range[] memory rs, uint256 n, uint256 x, uint256 p) private view {
        uint256 k0;
        uint256 k1;
        for (uint256 i; i < n; ++i) {
            uint256 k = rs[i].kind & 0xff;
            if (i < 32) k0 |= k << (i << 3);
            else k1 |= k << ((i - 32) << 3);
        }
        assembly ("memory-safe") {
            mstore(p, k0)
            mstore(add(p, 0x20), k1)
        }
        p = _words(slotOf(L.feePpm), 1, p + 0x40);
        p = _words(slotOf(L.feeStartPpm), 2, p);
        assembly ("memory-safe") {
            for { let i := 0 } lt(i, 0x180) { i := add(i, 0x20) } { mstore(add(p, i), mload(add(x, i))) }
        }
    }

    function _words(uint256 slot, uint256 k, uint256 p) private view returns (uint256 q) {
        assembly ("memory-safe") {
            for { let i := 0 } lt(i, k) { i := add(i, 1) } { mstore(add(p, shl(5, i)), sload(add(slot, i))) }
            q := add(p, shl(5, k))
        }
    }



    function tailWords(S.LaunchV2 storage L) internal view returns (uint256 p) {
        address a = L.data;
        uint256 n = L.nRanges;
        assembly ("memory-safe") {
            p := mload(0x40)
            mstore(0x40, add(p, shl(5, T_WORDS)))
        }
        if (a == address(0)) {
            tail(L, p);
            return p;
        }
        assembly ("memory-safe") {
            extcodecopy(a, p, add(1, mul(n, REC)), shl(5, T_WORDS))
        }
    }


    function unpackM(uint256 src, uint256 dst, uint256 stride, uint256 bits, uint256 n) internal pure {
        assembly ("memory-safe") {
            let mask := sub(shl(bits, 1), 1)
            let w := 0
            for { let i := 0 } lt(i, n) { i := add(i, 1) } {
                let at := mul(i, bits)
                let r := and(at, 255)
                if iszero(r) { w := mload(add(src, shl(5, shr(8, at)))) }
                mstore(add(dst, mul(i, stride)), and(shr(r, w), mask))
            }
        }
    }



    function unpack(uint256 slot, uint256 dst, uint256 stride, uint256 bits, uint256 n) internal view {
        assembly ("memory-safe") {
            let mask := sub(shl(bits, 1), 1)
            let w := 0
            for { let i := 0 } lt(i, n) { i := add(i, 1) } {
                let at := mul(i, bits)
                let r := and(at, 255)
                if iszero(r) { w := sload(add(slot, shr(8, at))) }
                mstore(add(dst, mul(i, stride)), and(shr(r, w), mask))
            }
        }
    }

    function slotOf(uint128[48] storage a) internal pure returns (uint256 s) {
        assembly ("memory-safe") {
            s := a.slot
        }
    }

    function slotOf(uint64[48] storage a) internal pure returns (uint256 s) {
        assembly ("memory-safe") {
            s := a.slot
        }
    }

    function slotOf(uint32[48] storage a) internal pure returns (uint256 s) {
        assembly ("memory-safe") {
            s := a.slot
        }
    }

    function slotOf(uint16[48] storage a) internal pure returns (uint256 s) {
        assembly ("memory-safe") {
            s := a.slot
        }
    }

    function slotOf(uint8[48] storage a) internal pure returns (uint256 s) {
        assembly ("memory-safe") {
            s := a.slot
        }
    }

    function slotOf(uint32[5] storage a) internal pure returns (uint256 s) {
        assembly ("memory-safe") {
            s := a.slot
        }
    }

    function slotOf(uint128[BANDS] storage a) internal pure returns (uint256 s) {
        assembly ("memory-safe") {
            s := a.slot
        }
    }

    function slotOf(uint128[BANDS + 1] storage a) internal pure returns (uint256 s) {
        assembly ("memory-safe") {
            s := a.slot
        }
    }

    function slotOf(uint64[BANDS] storage a) internal pure returns (uint256 s) {
        assembly ("memory-safe") {
            s := a.slot
        }
    }

    function ptrOf(uint256[] memory a) internal pure returns (uint256 p) {
        assembly ("memory-safe") {
            p := add(a, 0x20)
        }
    }

    function ptrOf(uint256[BANDS] memory a) internal pure returns (uint256 p) {
        assembly ("memory-safe") {
            p := a
        }
    }

    function ptrOf(uint256[BANDS + 1] memory a) internal pure returns (uint256 p) {
        assembly ("memory-safe") {
            p := a
        }
    }

    function panic(uint256 code) internal pure {
        assembly ("memory-safe") {
            mstore(0x00, 0x4e487b71)
            mstore(0x20, code)
            revert(0x1c, 0x24)
        }
    }

    function _u64(uint256 x) private pure returns (uint64) {
        if (x > M64) revert IFloorAmm.Overflow();
        return uint64(x);
    }

    function _u32(uint256 x) private pure returns (uint32) {
        if (x > type(uint32).max) revert IFloorAmm.Overflow();
        return uint32(x);
    }

    function _u128(uint256 x) private pure returns (uint128) {
        if (x > M128) revert IFloorAmm.Overflow();
        return uint128(x);
    }



    function row(S.LaunchV2 storage L) internal view returns (W.SplitRow memory r) {
        r.phiBps = L.phiBps;
        r.ckBps = L.ckBps;
        r.wcBps = L.wcBps;
        r.cShareBps = 5_000;
        r.msClass = L.msClass;


        r.platformMsBps = L.flags & 1 != 0 ? L.platformMsBps : 0;
        r.floorMsBps = L.flags & 2 != 0 ? L.floorMsBps : 0;
        r.supply = L.supply;
        r.dead = L.deadTokens;
        uint256 n = L.nRanges;

        if (n > 48) panic(0x32);
        uint256 t = tailWords(L);


        uint16[] memory psi;
        uint16[] memory theta;
        uint32[] memory cap;
        assembly ("memory-safe") {
            let sz := shl(5, add(n, 1))
            psi := mload(0x40)
            theta := add(psi, sz)
            cap := add(theta, sz)
            mstore(0x40, add(cap, sz))
            mstore(psi, n)
            mstore(theta, n)
            mstore(cap, n)
        }
        r.psi = psi;
        r.theta = theta;
        r.msCap = cap;
        uint256 pp;
        uint256 pt;
        uint256 pm;
        assembly ("memory-safe") {
            pp := add(psi, 0x20)
            pt := add(theta, 0x20)
            pm := add(cap, 0x20)
        }
        unpackM(t + (T_PSI << 5), pp, 0x20, 16, n);
        unpackM(t + (T_THETA << 5), pt, 0x20, 16, n);
        unpackM(t + (T_MS_CAP << 5), pm, 0x20, 32, n);
    }



    function summary(S.LaunchV2 storage L, W.Book memory b) internal view returns (TradeAfter memory a) {
        a.sqrtP = b.sqrtP;
        a.sqrtF = b.sqrtF;
        a.floor = b.floor;
        a.cushion = W.ckMoney(b);
        (bool ok, uint256 s) = Sup.circulating(L.supply, 0, W.forSale(b), W.boughtBack(b), L.deadTokens);
        a.sCirc = ok ? s * TOKEN_SCALE : 0;
        a.bidMoney = W.bidMoney(b);
    }



    function commit(S.LaunchV2 storage L, W.Book memory b) internal {
        L.sqrtP = _u128(b.sqrtP);
        L.sqrtF = _u128(b.sqrtF);
        L.sqrtLMax = _u128(b.sqrtLMax);
        L.f = _u128(b.floor);

        uint256 nb = b.nBands;
        if (nb > W.BANDS_MAX) panic(0x32);
        uint256 nw = L.nBands;
        if (nw > W.BANDS_MAX) nw = W.BANDS_MAX;
        if (nw < nb) nw = nb;
        L.nBands = uint8(nb);
        L.nC = uint8(b.nC);
        pack(slotOf(L.bandMoney), ptrOf(b.bandMoney), 0, false, 128, nw);
        pack(slotOf(L.bandF), ptrOf(b.bandF), 0, false, 128, nw);
        pack(slotOf(L.bandFClaim), ptrOf(b.bandFClaim), 0, false, 128, nw);
        pack(slotOf(L.bandEdge), ptrOf(b.bandEdge), 0, false, 128, nw + 1);
        L.ckAtF = _u128(b.ckAtF);
        L.ckFloorTokens = _u64(b.ckFloorTokens);
        uint256 kw = _u128(b.kAtF) | (uint256(_u64(b.kFloorTokens)) << 128) | (b.kpot ? 1 << 192 : 0)
            | (uint256(_u32(b.kKept)) << 200);
        S.KPotV2 storage kp = L.kpot;
        assembly ("memory-safe") {
            sstore(kp.slot, kw)
        }
        L.graduated = b.graduated ? 1 : 0;
        uint256 n = b.nRanges;
        W.Range[] memory rs = b.ranges;
        uint256 m = n < rs.length ? n : rs.length;
        if (m > 48) m = 48;
        uint256 rp;
        assembly ("memory-safe") {
            rp := rs
        }

        if (L.data != address(0)) packSold(slotOf(L.rngAskLeft), rp, m);
        else pack(slotOf(L.rngAskLeft), rp, 0x60, true, 64, m);
        pack(slotOf(L.rngBack), rp, 0x80, true, 64, m);
        pack(slotOf(L.rngPlace), rp, 0xa0, true, 128, m);
        if (n > m) panic(0x32);
        L.floorTokens = _u64(b.floorTokens);
        pack(slotOf(L.bandTokens), ptrOf(b.bandTokens), 0, false, 64, nw);
    }




    function pack(uint256 slot, uint256 src, uint256 off, bool ind, uint256 bits, uint256 n) internal {
        bool bad;
        assembly ("memory-safe") {
            let mask := sub(shl(bits, 1), 1)
            let w := 0
            for { let i := 0 } lt(i, n) { i := add(i, 1) } {
                let at := mul(i, bits)
                let r := and(at, 255)
                let a := add(src, shl(5, i))
                if ind { a := add(mload(add(src, shl(5, add(i, 1)))), off) }
                let v := mload(a)
                if gt(v, mask) {
                    bad := 1
                    break
                }
                w := or(w, shl(r, v))
                let top := add(r, bits)
                let last := eq(add(i, 1), n)
                if or(eq(top, 256), last) {
                    let s := add(slot, shr(8, at))
                    if lt(top, 256) { w := or(w, and(sload(s), not(sub(shl(top, 1), 1)))) }
                    sstore(s, w)
                    w := 0
                }
            }
        }
        if (bad) revert IFloorAmm.Overflow();
    }



    function packSold(uint256 slot, uint256 rs, uint256 n) internal {
        bool bad;
        assembly ("memory-safe") {
            let w := 0
            let e := add(rs, shl(5, n))
            let j := 0
            for { let p := rs } lt(p, e) {} {
                p := add(p, 0x20)
                let r := mload(p)
                let t := mload(add(r, 0x40))
                let v := mload(add(r, 0x60))
                if gt(v, t) {
                    bad := 1
                    break
                }
                v := sub(t, v)
                if gt(v, 0xffffffffffffffff) {
                    bad := 1
                    break
                }
                w := or(w, shl(j, v))
                j := add(j, 64)
                if or(eq(j, 256), eq(p, e)) {
                    if lt(j, 256) { w := or(w, and(sload(slot), not(sub(shl(j, 1), 1)))) }
                    sstore(slot, w)
                    slot := add(slot, 1)
                    w := 0
                    j := 0
                }
            }
        }
        if (bad) revert IFloorAmm.Overflow();
    }
}
