// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {FloorDealEscrowV2 as De} from "./FloorDealEscrowV2.sol";
import {FloorDealEscrowV3 as D3} from "./FloorDealEscrowV3.sol";
import {FloorDealFeeV2 as Df} from "./FloorDealFeeV2.sol";





library FloorDealAgency {
    uint256 internal constant KOLS_MAX = 10;
    uint16 internal constant DEAL_BPS_MAX = D3.AGENCY_BPS_MAX;
    uint256 internal constant KOL_BPS_TOTAL = 10_000;
    uint8 internal constant PLACE_AGENCY = 255;
    uint8 internal constant STATUS_OFFERED = 1;
    uint8 internal constant STATUS_LOCKED = 2;
    uint8 internal constant END_LIVE = 0;
    uint8 internal constant END_WITHDRAWN = 1;
    uint8 internal constant END_REFUNDED = 2;
    uint8 internal constant END_CANCELLED = 3;
    uint8 internal constant CANCEL_BY_LAUNCHER = De.CANCEL_BY_LAUNCHER;
    uint8 internal constant CANCEL_BY_AGENCY = De.CANCEL_BY_KOL;

    uint256 internal constant NATIVE_PUSH_GAS = 50_000;
    uint256 internal constant TOKEN_PUSH_GAS = 100_000;

    uint8 internal constant E_ROSTER = 16;
    uint8 internal constant E_STATE = 17;
    uint8 internal constant E_REQUIRED = 18;


    uint8 internal constant ST_OFFERED = 0;
    uint8 internal constant ST_WITHDRAWN = 1;
    uint8 internal constant ST_EXPIRED_OFFER = 2;
    uint8 internal constant ST_LOCKED = 3;
    uint8 internal constant ST_EXPIRED_LOCKED = 4;
    uint8 internal constant ST_RELEASED_ALL = 5;
    uint8 internal constant ST_SETTLED = 6;
    uint8 internal constant ST_CANCELLED = 7;
    uint8 internal constant ST_REFUNDED = 8;
    uint8 internal constant ST_UNKNOWN = 10;

    struct Release {
        uint256 fee;
        uint256[3] refs;
        uint256 feeRest;
        uint256 agency;
        uint256 dust;
        uint256[10] parts;
        uint8 n;
    }


    function requiredHash(bytes32[] memory keys) internal pure returns (uint8 err, bytes32 h) {
        uint256 n = keys.length;
        if (n > KOLS_MAX) return (E_REQUIRED, 0);
        if (n == 0) return (0, 0);
        bytes32[] memory s = new bytes32[](n);
        for (uint256 i; i < n; ++i) s[i] = keys[i];
        for (uint256 i = 1; i < n; ++i) {
            for (uint256 j = i; j > 0 && s[j - 1] > s[j]; --j) (s[j - 1], s[j]) = (s[j], s[j - 1]);
        }
        h = keccak256(abi.encodePacked(s));
    }



    function checkOpenAgency(
        uint8[] memory kinds,
        uint256[] memory targets,
        uint256[] memory amounts,
        uint256 agencyBps,
        bytes32 agency,
        bytes32 launcher,
        uint256 nRequired,
        bytes32 reqHash,
        int256 now_,
        int256 expiry
    ) internal pure returns (uint8 err, uint256 total) {
        (err, total) = D3.checkOpenV3(kinds, targets, amounts, agencyBps, agencyBps != 0, now_, expiry);
        if (err != 0) return (err, 0);
        if (agency == 0 || agency == launcher) return (D3.E_AGENCY, 0);
        if (nRequired > KOLS_MAX || (reqHash == 0) != (nRequired == 0)) return (E_REQUIRED, 0);
    }

    function _sharesOk(uint16[] memory kolBps) private pure returns (bool) {
        uint256 n = kolBps.length;
        if (n == 0 || n > KOLS_MAX) return false;
        uint256 s;
        for (uint256 i; i < n; ++i) s += kolBps[i];
        return s == KOL_BPS_TOTAL;
    }


    function checkRoster(
        uint8 status,
        uint8 end,
        int256 now_,
        int256 expiry,
        bytes32 agency,
        bytes32 launcher,
        bytes32[] memory kols,
        uint16[] memory kolBps,
        uint256 mask,
        uint256 nRequired,
        bytes32 reqHash
    ) internal pure returns (uint8) {
        uint8 e = checkOffered(status, end);
        if (e != 0) return e;
        if (now_ > type(int64).max - De.MIN_LIFE_SECS || now_ + De.MIN_LIFE_SECS > expiry) return De.E_EXPIRY;
        uint256 n = kols.length;
        if (n == 0 || n > KOLS_MAX || kolBps.length != n || !_sharesOk(kolBps)) return E_ROSTER;
        for (uint256 i; i < n; ++i) {
            bytes32 k = kols[i];
            if (kolBps[i] == 0 || k == 0 || k == agency || k == launcher) return E_ROSTER;
            for (uint256 j; j < i; ++j) if (kols[j] == k) return E_ROSTER;
        }
        if (mask >> n != 0) return E_ROSTER;
        bytes32[] memory req = new bytes32[](nRequired > n ? n : nRequired);
        uint256 m;
        for (uint256 k; k < n; ++k) {
            if (mask & (1 << k) == 0) continue;
            if (m == req.length) return E_ROSTER;
            req[m++] = kols[k];
        }
        if (m != nRequired) return E_ROSTER;
        (uint8 he, bytes32 h) = requiredHash(req);
        if (he != 0) return he;
        if (h != reqHash) return E_ROSTER;
        return 0;
    }

    function _bps(uint256 x, uint256 bps) private pure returns (uint256) {
        return x == 0 || bps == 0 ? 0 : x * bps / 10_000;
    }



    function splitAgencyRelease(uint256 amount, uint256 feeBps, uint256 agencyBps, bool[3] memory present, uint16[] memory kolBps)
        internal
        pure
        returns (uint8 err, Release memory r)
    {
        if (!_sharesOk(kolBps)) return (E_ROSTER, r);
        if (agencyBps > DEAL_BPS_MAX) return (D3.E_AGENCY, r);
        bool ok;
        uint256 rest;
        (ok, r.fee, rest) = Df.dealFee(amount, feeBps);
        if (!ok) return (De.E_OVERFLOW, r);
        uint256[3] memory tb = [D3.REF_BPS_1, D3.REF_BPS_2, D3.REF_BPS_3];
        uint256 left = r.fee;
        for (uint256 i; i < 3; ++i) {
            if (!present[i] || tb[i] == 0) continue;
            uint256 s = _bps(r.fee, tb[i]);
            if (s > left) s = left;
            r.refs[i] = s;
            left -= s;
        }
        r.feeRest = left;
        uint256 pool;
        (, r.agency, pool) = Df.dealFee(rest, agencyBps);
        uint256 paid;
        uint256 n = kolBps.length;
        for (uint256 k; k < n; ++k) {
            uint256 p = _bps(pool, kolBps[k]);
            r.parts[k] = p;
            paid += p;
        }
        r.dust = pool - paid;
        r.n = uint8(n);
    }



    function leaveRoster(uint16[] memory kolBps, uint256 place) internal pure returns (uint8 err, uint16[10] memory out) {
        if (!_sharesOk(kolBps) || place >= kolBps.length || kolBps[place] == 0) return (E_ROSTER, out);
        uint256 b = kolBps[place];
        uint256 s = KOL_BPS_TOTAL - b;
        if (s == 0) return (E_ROSTER, out);
        uint256 given;
        uint256 n = kolBps.length;
        for (uint256 k; k < n; ++k) {
            uint256 old = kolBps[k];
            if (k != place && old > 0) {
                uint256 add = b * old / s;
                out[k] = uint16(old + add);
                given += add;
            }
        }
        uint256 rest = b - given;
        for (uint256 k; k < n && rest != 0; ++k) {
            if (k != place && out[k] > 0) {
                ++out[k];
                --rest;
            }
        }
    }

    function allReleased(uint8 released, uint8 n) internal pure returns (bool) {
        uint256 m = n > De.STEPS_MAX ? De.STEPS_MAX : n;
        uint8 mask = m >= 8 ? 0xff : uint8((1 << m) - 1);
        return released & mask == mask;
    }

    function checkOffered(uint8 status, uint8 end) internal pure returns (uint8) {
        return status != STATUS_OFFERED || end != END_LIVE ? E_STATE : 0;
    }

    function checkLocked(uint8 status, uint8 end) internal pure returns (uint8) {
        return status != STATUS_LOCKED || end != END_LIVE ? E_STATE : 0;
    }

    function checkLeave(uint8 status, uint8 end, uint8 released, uint8 n) internal pure returns (uint8) {
        uint8 e = checkLocked(status, end);
        if (e != 0) return e;
        return allReleased(released, n) ? De.E_DONE : 0;
    }

    function checkWithdraw(uint8 status, uint8 end, uint256[] memory amounts) internal pure returns (uint8 err, uint256 t) {
        err = checkOffered(status, end);
        if (err != 0) return (err, 0);
        for (uint256 i; i < amounts.length; ++i) {
            t += amounts[i];
            if (t > type(uint128).max) return (De.E_OVERFLOW, 0);
        }
    }

    function checkRefundAgency(uint8 status, uint8 end, uint8 released, uint256[] memory amounts, int256 now_, int256 expiry)
        internal
        pure
        returns (uint8 err, uint256 back)
    {
        if ((status != STATUS_OFFERED && status != STATUS_LOCKED) || end != END_LIVE) return (E_STATE, 0);
        return De.checkRefund(released, false, amounts, now_, expiry);
    }

    function checkCancelAgency(uint8 status, uint8 end, uint8 agreed, uint8 by, uint8 released, uint256[] memory amounts)
        internal
        pure
        returns (uint8 err, uint8 agreedOut, uint256 back)
    {
        err = checkLocked(status, end);
        if (err != 0) return (err, 0, 0);
        return De.checkCancel(agreed, by, released, false, amounts);
    }


    function checkClose(uint8 end, uint8 released, uint8 n, bool owedAny) internal pure returns (uint8) {
        return (end == END_LIVE && !allReleased(released, n)) || owedAny ? E_STATE : 0;
    }


    function rosterVolume(uint256[] memory vols) internal pure returns (uint256 s) {
        uint256 cap = type(uint128).max;
        for (uint256 i; i < vols.length; ++i) {
            uint256 v = vols[i];
            if (s >= cap || v >= cap - s) return cap;
            s += v;
        }
    }


    function agencyState(uint8 status, uint8 end, uint8 released, uint8 n, int256 now_, int256 expiry, bool owedAny) internal pure returns (uint8) {
        if (status == STATUS_OFFERED) {
            if (end == END_WITHDRAWN) return ST_WITHDRAWN;
            if (end == END_REFUNDED) return ST_EXPIRED_OFFER;
            if (end == END_LIVE) return now_ < expiry ? ST_OFFERED : ST_EXPIRED_OFFER;
            return ST_UNKNOWN;
        }
        if (status == STATUS_LOCKED) {
            if (end == END_CANCELLED) return ST_CANCELLED;
            if (end == END_REFUNDED) return ST_REFUNDED;
            if (end != END_LIVE) return ST_UNKNOWN;
            if (allReleased(released, n)) return owedAny ? ST_RELEASED_ALL : ST_SETTLED;
            return now_ < expiry ? ST_LOCKED : ST_EXPIRED_LOCKED;
        }
        return ST_UNKNOWN;
    }
}
