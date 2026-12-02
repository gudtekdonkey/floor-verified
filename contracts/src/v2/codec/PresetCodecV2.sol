// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IFloorAmm} from "../../interfaces/IFloorAmm.sol";
import {ROW_BANDS_MAX} from "../FloorBandsV2.sol";





library PresetCodecV2 {

    uint256 internal constant ROW_LEN = 2416;
    uint256 internal constant ROW_GLOBALS_LEN = 112;
    uint256 internal constant RANGE_ROW_LEN = 48;
    uint256 internal constant RANGES_MAX = 48;

    uint256 internal constant MS_CAP_OFF = 42;
    uint32 internal constant MS_CAP_PPM_MAX = 1_000_000;

    uint256 internal constant BANDS_MAX = ROW_BANDS_MAX;

    uint256 internal constant N_RANGES_OFF = 2;
    uint256 internal constant N_BANDS_OFF = 3;
    uint256 internal constant FLAGS_OFF = 4;
    uint256 internal constant TEAM_BUY_RULE_OFF = 5;
    uint256 internal constant PHI_OFF = 6;
    uint256 internal constant WC_OFF = 8;
    uint256 internal constant PSI_TAIL_OFF = 10;
    uint256 internal constant TEAM_BUY_SHARE_OFF = 12;
    uint256 internal constant TEAM_SLOT_MAX_OFF = 14;
    uint256 internal constant PLATFORM_MS_OFF = 16;
    uint256 internal constant FLOOR_MS_OFF = 18;
    uint256 internal constant FEE_PPM_OFF = 20;
    uint256 internal constant BANDS_OFF = 40;
    uint256 internal constant RAISE_OFF = 56;
    uint256 internal constant LAUNCH_CAP_OFF = 64;


    uint256 internal constant PAD_CK_OFF = 72;
    uint256 internal constant CK_TARGET_BPS_OFF = 74;


    uint256 internal constant FEE_START_OFF = 76;
    uint256 internal constant FEE_A_OFF = 96;
    uint256 internal constant FEE_B_OFF = 104;

    uint256 internal constant FEE_REL_ONE = 1 << 32;
    uint8 internal constant VERSION = 2;

    uint256 internal constant REL_ONE = 1 << 64;
    uint256 internal constant SHARE_PPB_TOTAL = 1_000_000_000;

    uint8 internal constant KIND_BONDING = 0;
    uint8 internal constant KIND_CLIMB = 1;
    uint8 internal constant KIND_SALE_BAND = 2;

    uint8 internal constant KIND_RETIRED_3 = 3;
    uint8 internal constant KIND_UNUSED = 4;
    uint8 internal constant KIND_TAIL = 5;
    uint8 internal constant MS_TEAM = 1;
    uint8 internal constant MS_HOLDER = 2;



    uint8 internal constant FLAG_PLATFORM_MS = 1;
    uint8 internal constant FLAG_FLOOR_MS = 2;
    uint8 internal constant FLAG_UNUSED_OTHER = 4;
    uint8 internal constant FLAGS_KNOWN = 0x07;
    uint256 internal constant PHI_MAX_BPS = 9_900;

    uint256 internal constant FEE_LEG_MAX_PPM = 10_000;
    uint256 internal constant FEE_SUM_MAX_PPM = 20_000;

    uint256 internal constant BAND_SHARE_DEFAULT_BPS = 5_000;
    uint256 internal constant BPS = 10_000;


    uint8 internal constant ERR_ROW_TOO_MANY_RANGES = 8;
    uint8 internal constant ERR_ROW_BANDS = 9;
    uint8 internal constant ERR_ROW_SHARES = 10;
    uint8 internal constant ERR_ROW_NOT_FEASIBLE = 11;
    uint8 internal constant ERR_RANGE_COVER = 18;
    uint8 internal constant ERR_ROW_LENGTH = 19;
    uint8 internal constant ERR_ROW_VERSION = 20;
    uint8 internal constant ERR_ROW_EDGES = 21;
    uint8 internal constant ERR_ROW_TAIL = 22;
    uint8 internal constant ERR_ROW_BOUNDS = 23;
    uint8 internal constant ERR_ROW_FEES = 24;
    uint8 internal constant ERR_ROW_TEAM = 25;
    uint8 internal constant ERR_ROW_FLAGS = 26;
    uint8 internal constant ERR_ROW_MS_CLASS = 27;
    uint8 internal constant ERR_ROW_NON_CANONICAL = 28;

    struct Band {
        uint16 widthBps;
        uint16 shareBps;
    }

    struct RangeRow {
        uint128 sqrtARel;
        uint128 sqrtBRel;
        uint32 sharePpb;
        uint16 thetaBps;
        uint16 psiBps;
        uint8 kind;
        uint8 class;
        uint32 msCapPpm;
    }


    struct Row {
        uint8 msClass;
        uint8 nRanges;
        uint8 nBands;
        uint8 flags;
        uint8 teamBuyRule;
        uint16 phiBps;
        uint16 wcBps;
        uint16 psiTailBps;
        uint16 teamBuyShareBps;
        uint16 teamSlotMaxBps;
        uint16 platformMsBps;
        uint16 floorMsBps;
        uint32[5] feePpm;
        Band[4] bands;
        uint64 raiseUsdCents;
        uint64 launchCapUsdCents;
        uint16 ckTargetBps;
        uint32[5] feeStartPpm;
        uint64 feeARel;
        uint64 feeBRel;
        RangeRow[48] ranges;
    }


    struct SplitRow {
        uint16 phiBps;
        uint16 ckBps;
        uint16 wcBps;
        uint16 cShareBps;
        uint8 msClass;
        uint16 platformMsBps;
        uint16 floorMsBps;
    }

    function _fail(uint8 e) private pure {
        revert IFloorAmm.MathFailed(e);
    }



    function _get(bytes memory b, uint256 off, uint256 n) private pure returns (uint256 v) {
        assembly ("memory-safe") {
            let p := add(add(b, 32), off)
            for { let i := 0 } lt(i, n) { i := add(i, 1) } {
                v := or(v, shl(mul(8, i), byte(0, mload(add(p, i)))))
            }
        }
    }

    function _put(bytes memory b, uint256 off, uint256 v, uint256 n) private pure {
        assembly ("memory-safe") {
            let p := add(add(b, 32), off)
            for { let i := 0 } lt(i, n) { i := add(i, 1) } {
                mstore8(add(p, i), and(shr(mul(8, i), v), 0xff))
            }
        }
    }


    function _zero(bytes memory b, uint256 off, uint256 n) private pure returns (bool z) {
        z = true;
        for (uint256 i; i < n; i += 32) {
            uint256 w = n - i < 32 ? n - i : 32;
            if (_word(b, off + i, w) != 0) return false;
        }
    }

    function _word(bytes memory b, uint256 off, uint256 n) private pure returns (uint256 v) {
        assembly ("memory-safe") {
            v := shr(mul(8, sub(32, n)), mload(add(add(b, 32), off)))
        }
    }





    function encode(Row memory r) internal pure returns (bytes memory b) {
        b = new bytes(ROW_LEN);
        uint256 nb = r.nBands < BANDS_MAX ? r.nBands : BANDS_MAX;
        uint256 n = r.nRanges < RANGES_MAX ? r.nRanges : RANGES_MAX;
        _put(b, 0, VERSION, 1);
        _put(b, 1, r.msClass, 1);
        _put(b, N_RANGES_OFF, n, 1);
        _put(b, N_BANDS_OFF, nb, 1);
        _put(b, FLAGS_OFF, r.flags, 1);
        _put(b, TEAM_BUY_RULE_OFF, r.teamBuyRule, 1);
        _put(b, PHI_OFF, r.phiBps, 2);
        _put(b, WC_OFF, r.wcBps, 2);
        _put(b, PSI_TAIL_OFF, r.psiTailBps, 2);
        _put(b, TEAM_BUY_SHARE_OFF, r.teamBuyShareBps, 2);
        _put(b, TEAM_SLOT_MAX_OFF, r.teamSlotMaxBps, 2);
        _put(b, PLATFORM_MS_OFF, r.platformMsBps, 2);
        _put(b, FLOOR_MS_OFF, r.floorMsBps, 2);
        _put(b, RAISE_OFF, r.raiseUsdCents, 8);
        _put(b, LAUNCH_CAP_OFF, r.launchCapUsdCents, 8);
        _put(b, CK_TARGET_BPS_OFF, r.ckTargetBps, 2);
        for (uint256 i; i < 5; ++i) {
            _put(b, FEE_PPM_OFF + 4 * i, r.feePpm[i], 4);
            _put(b, FEE_START_OFF + 4 * i, r.feeStartPpm[i], 4);
        }
        _put(b, FEE_A_OFF, r.feeARel, 8);
        _put(b, FEE_B_OFF, r.feeBRel, 8);
        for (uint256 i; i < nb; ++i) {
            _put(b, BANDS_OFF + 4 * i, r.bands[i].widthBps, 2);
            _put(b, BANDS_OFF + 2 + 4 * i, r.bands[i].shareBps, 2);
        }
        for (uint256 i; i < n; ++i) {
            uint256 o = ROW_GLOBALS_LEN + RANGE_ROW_LEN * i;
            RangeRow memory g = r.ranges[i];
            _put(b, o, g.sqrtARel, 16);
            _put(b, o + 16, g.sqrtBRel, 16);
            _put(b, o + 32, g.sharePpb, 4);
            _put(b, o + 36, g.thetaBps, 2);
            _put(b, o + 38, g.psiBps, 2);
            _put(b, o + 40, g.kind, 1);
            _put(b, o + 41, g.class, 1);
            _put(b, o + MS_CAP_OFF, g.msCapPpm, 4);
        }
    }



    function rangeAt(bytes memory b, uint256 i) internal pure returns (RangeRow memory g) {
        if (b.length != ROW_LEN) _fail(ERR_ROW_LENGTH);
        assert(i < RANGES_MAX);
        uint256 o = ROW_GLOBALS_LEN + RANGE_ROW_LEN * i;
        g.sqrtARel = uint128(_get(b, o, 16));
        g.sqrtBRel = uint128(_get(b, o + 16, 16));
        g.sharePpb = uint32(_get(b, o + 32, 4));
        g.thetaBps = uint16(_get(b, o + 36, 2));
        g.psiBps = uint16(_get(b, o + 38, 2));
        g.kind = uint8(_get(b, o + 40, 1));
        g.class = uint8(_get(b, o + 41, 1));
        g.msCapPpm = uint32(_get(b, o + MS_CAP_OFF, 4));
    }




    function decode(bytes memory b) internal pure returns (Row memory r) {
        if (b.length != ROW_LEN) _fail(ERR_ROW_LENGTH);
        if (_get(b, 0, 1) != VERSION) _fail(ERR_ROW_VERSION);
        uint256 n = _get(b, N_RANGES_OFF, 1);
        uint256 nb = _get(b, N_BANDS_OFF, 1);
        if (n > RANGES_MAX) _fail(ERR_ROW_TOO_MANY_RANGES);
        if (nb > BANDS_MAX) _fail(ERR_ROW_BANDS);
        if (_get(b, PAD_CK_OFF, 2) != 0 || !_zero(b, BANDS_OFF + 4 * nb, 4 * (BANDS_MAX - nb))) _fail(ERR_ROW_NON_CANONICAL);
        for (uint256 i; i < RANGES_MAX; ++i) {
            uint256 o = ROW_GLOBALS_LEN + RANGE_ROW_LEN * i;
            uint256 pad = MS_CAP_OFF + 4;
            bool clean = i < n ? _zero(b, o + pad, RANGE_ROW_LEN - pad) : _zero(b, o, RANGE_ROW_LEN);
            if (!clean) _fail(ERR_ROW_NON_CANONICAL);
        }
        r.msClass = uint8(_get(b, 1, 1));
        r.nRanges = uint8(n);
        r.nBands = uint8(nb);
        r.flags = uint8(_get(b, FLAGS_OFF, 1));
        r.teamBuyRule = uint8(_get(b, TEAM_BUY_RULE_OFF, 1));
        r.phiBps = uint16(_get(b, PHI_OFF, 2));
        r.wcBps = uint16(_get(b, WC_OFF, 2));
        r.psiTailBps = uint16(_get(b, PSI_TAIL_OFF, 2));
        r.teamBuyShareBps = uint16(_get(b, TEAM_BUY_SHARE_OFF, 2));
        r.teamSlotMaxBps = uint16(_get(b, TEAM_SLOT_MAX_OFF, 2));
        r.platformMsBps = uint16(_get(b, PLATFORM_MS_OFF, 2));
        r.floorMsBps = uint16(_get(b, FLOOR_MS_OFF, 2));
        r.raiseUsdCents = uint64(_get(b, RAISE_OFF, 8));
        r.launchCapUsdCents = uint64(_get(b, LAUNCH_CAP_OFF, 8));
        r.ckTargetBps = uint16(_get(b, CK_TARGET_BPS_OFF, 2));
        r.feeARel = uint64(_get(b, FEE_A_OFF, 8));
        r.feeBRel = uint64(_get(b, FEE_B_OFF, 8));
        for (uint256 i; i < 5; ++i) {
            r.feePpm[i] = uint32(_get(b, FEE_PPM_OFF + 4 * i, 4));
            r.feeStartPpm[i] = uint32(_get(b, FEE_START_OFF + 4 * i, 4));
        }
        for (uint256 i; i < nb; ++i) {
            r.bands[i] = Band(uint16(_get(b, BANDS_OFF + 4 * i, 2)), uint16(_get(b, BANDS_OFF + 2 + 4 * i, 2)));
        }
        for (uint256 i; i < n; ++i) {
            r.ranges[i] = rangeAt(b, i);
        }
    }


    function hashInput(bytes memory b) internal pure returns (bytes memory) {
        return b;
    }

    function rowHash(bytes memory b) internal pure returns (bytes32) {
        return keccak256(hashInput(b));
    }



    function settleRow(Row memory r) internal pure returns (SplitRow memory s) {
        s.phiBps = r.phiBps;
        s.ckBps = r.ckTargetBps;
        s.wcBps = r.wcBps;
        s.cShareBps = 5_000;
        s.msClass = r.msClass;
        s.platformMsBps = r.flags & FLAG_PLATFORM_MS != 0 ? r.platformMsBps : 0;
        s.floorMsBps = r.flags & FLAG_FLOOR_MS != 0 ? r.floorMsBps : 0;
    }




    function specOk(Row memory r) internal pure {
        _structure(r);
        _bounds(r);
        _economics(r);
    }


    function specOkGenesis(Row memory r) internal pure {
        specOk(r);
        if (r.teamBuyShareBps != 0) _fail(ERR_ROW_TEAM);
    }

    function _structure(Row memory r) private pure {
        uint256 n = r.nRanges;
        if (n > RANGES_MAX) _fail(ERR_ROW_TOO_MANY_RANGES);
        if (n < 2) _fail(ERR_ROW_TAIL);
        if (r.nBands == 0 || r.nBands > BANDS_MAX) _fail(ERR_ROW_BANDS);
        uint256 shares;
        for (uint256 i; i < n; ++i) {
            RangeRow memory x = r.ranges[i];
            uint8 k = x.kind;
            if (
                k > KIND_TAIL || k == KIND_RETIRED_3 || (k == KIND_BONDING) != (i == 0) || (k == KIND_TAIL) != (i + 1 == n)
                    || (k == KIND_UNUSED && i + 2 != n)
            ) _fail(ERR_ROW_EDGES);
            if (x.sqrtARel == 0 || (i > 0 && x.sqrtARel != r.ranges[i - 1].sqrtBRel)) _fail(ERR_ROW_EDGES);
            if (k == KIND_TAIL) {
                if (x.sqrtBRel != 0) _fail(ERR_ROW_TAIL);
            } else if (x.sqrtBRel < x.sqrtARel || (x.sqrtARel == x.sqrtBRel && k == KIND_CLIMB)) {

                _fail(ERR_ROW_EDGES);
            }
            if (x.sharePpb == 0 && k != KIND_TAIL) _fail(ERR_ROW_SHARES);
            shares += x.sharePpb;
        }
        if (r.ranges[0].sqrtARel != REL_ONE || r.ranges[0].sqrtBRel != r.ranges[0].sqrtARel) _fail(ERR_ROW_EDGES);
        if (shares != SHARE_PPB_TOTAL) _fail(ERR_ROW_SHARES);
    }

    function _bounds(Row memory r) private pure {
        uint256 nb = r.nBands;
        uint256 wc;
        uint256 share;
        bool zeroWidth;
        for (uint256 i; i < nb; ++i) {
            wc += r.bands[i].widthBps;
            share += r.bands[i].shareBps;
            if (r.bands[i].widthBps == 0) zeroWidth = true;
        }
        if (zeroWidth || wc != r.wcBps || wc >= BPS || share > BPS) _fail(ERR_ROW_BANDS);
        if (
            r.phiBps == 0 || r.phiBps > PHI_MAX_BPS || r.psiTailBps == 0
                || r.psiTailBps > BPS
                || uint256(r.platformMsBps) + r.floorMsBps > BPS || r.raiseUsdCents == 0 || r.launchCapUsdCents == 0 || !_rangeBounds(r)
        ) _fail(ERR_ROW_BOUNDS);
        bool noCurve = r.feeARel == 0 && r.feeBRel == 0 && !_anyLeg(r.feeStartPpm);
        if (_legsBad(r.feePpm) || (!noCurve && (_legsBad(r.feeStartPpm) || r.feeARel == 0 || r.feeBRel <= r.feeARel))) {
            _fail(ERR_ROW_FEES);
        }
        if (r.teamBuyRule != 0 || r.teamBuyShareBps > BPS || r.teamSlotMaxBps > BPS) _fail(ERR_ROW_TEAM);
        if (r.flags & ~FLAGS_KNOWN != 0) _fail(ERR_ROW_FLAGS);
        if (r.msClass != MS_TEAM && r.msClass != MS_HOLDER) _fail(ERR_ROW_MS_CLASS);
    }


    function _legsBad(uint32[5] memory f) private pure returns (bool) {
        uint256 sum;
        for (uint256 i; i < 5; ++i) {
            if (f[i] > FEE_LEG_MAX_PPM) return true;
            sum += f[i];
        }
        return sum > FEE_SUM_MAX_PPM;
    }

    function _anyLeg(uint32[5] memory f) private pure returns (bool) {
        return f[0] != 0 || f[1] != 0 || f[2] != 0 || f[3] != 0 || f[4] != 0;
    }


    function _rangeBounds(Row memory r) private pure returns (bool) {
        for (uint256 i; i < r.nRanges; ++i) {
            RangeRow memory x = r.ranges[i];
            if (x.thetaBps > BPS || x.psiBps == 0 || x.psiBps > BPS || x.class > MS_HOLDER || x.msCapPpm > MS_CAP_PPM_MAX) {
                return false;
            }
        }
        return true;
    }


    function _mul(uint256 a, uint256 m) private pure returns (uint256) {
        if (m != 0 && a > type(uint256).max / m) revert IFloorAmm.Overflow();
        return a * m;
    }

    function _add(uint256 a, uint256 b) private pure returns (uint256) {
        if (a > type(uint256).max - b) revert IFloorAmm.Overflow();
        return a + b;
    }


    function _mul128(uint256 a, uint256 m) private pure returns (uint256 v) {
        v = a * m;
        if (v > type(uint128).max) revert IFloorAmm.Overflow();
    }


    function _money(RangeRow memory x) private pure returns (uint256) {
        return _mul(uint256(x.sqrtARel) * x.sqrtBRel, x.sharePpb);
    }




    function _economics(Row memory r) private pure {
        uint256 phi = r.phiBps;
        uint256 n = r.nRanges;

        uint256 f10 = _mul(_money(r.ranges[0]), BPS);
        uint256 s = r.ranges[0].sharePpb;
        for (uint256 i = 1; i + 1 < n; ++i) {
            RangeRow memory x = r.ranges[i];
            uint256 ra = x.sqrtARel;
            uint256 rb = x.sqrtBRel;
            if (rb > ra && x.kind != KIND_UNUSED) {

                uint256 lo = _mul128(ra, BPS);
                uint256 hi = _mul128(rb, phi);
                if (lo <= hi) _fail(ERR_RANGE_COVER);
                uint256 have = _mul(rb * (lo - hi), x.sharePpb);
                uint256 need = _mul(_mul(rb * rb - ra * ra, phi), s);
                if (have < need) _fail(ERR_RANGE_COVER);
            }
            s += x.sharePpb;

            uint256 need10 = _mul(_mul(rb * rb, phi), s);
            uint256 all = _add(f10, _mul(_money(x), BPS));
            uint256 hiF = f10 > need10 ? f10 : need10;
            f10 = all < hiF ? all : hiF;
            if (f10 < need10) _fail(ERR_ROW_NOT_FEASIBLE);
        }
    }
}
