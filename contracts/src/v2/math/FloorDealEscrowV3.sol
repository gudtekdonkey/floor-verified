// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {FloorDealFeeV2 as Df} from "./FloorDealFeeV2.sol";
import {FloorDealEscrowV2 as De} from "./FloorDealEscrowV2.sol";
import {FloorRewards as Rw} from "../../libraries/FloorRewards.sol";





library FloorDealEscrowV3 {
    uint8 internal constant STEP_MCAP = 0;
    uint8 internal constant STEP_VOLUME = 1;
    uint8 internal constant STEP_UPFRONT = 2;

    uint16 internal constant AGENCY_BPS_MAX = 3_000;
    int256 internal constant PROOF_WINDOW_SECS = 86_400;

    uint8 internal constant PROOF_NONE = 0;
    uint8 internal constant PROOF_WAITING = 1;
    uint8 internal constant PROOF_SUBMITTED = 2;
    uint8 internal constant PROOF_OBJECTED = 3;
    uint8 internal constant PROOF_RESUBMITTED = 4;


    uint8 internal constant VIEW_NONE = 0;
    uint8 internal constant VIEW_WAITING = 1;
    uint8 internal constant VIEW_OPEN = 2;
    uint8 internal constant VIEW_OBJECTED = 3;
    uint8 internal constant VIEW_ARMED = 4;

    uint8 internal constant E_AGENCY = 10;
    uint8 internal constant E_PROOF_NOT_REQUIRED = 11;
    uint8 internal constant E_PROOF_STATE = 12;
    uint8 internal constant E_WINDOW_CLOSED = 13;
    uint8 internal constant E_NO_OBJECTION_LEFT = 14;
    uint8 internal constant E_NOT_PROVEN = 15;



    uint256 internal constant REF_BPS_1 = Rw.TRADER_REF_BPS_1;
    uint256 internal constant REF_BPS_2 = Rw.TRADER_REF_BPS_2;
    uint256 internal constant REF_BPS_3 = Rw.TRADER_REF_BPS_3;

    struct Release {
        uint256 fee;
        uint256[3] refs;
        uint256 feeRest;
        uint256 agency;
        uint256 kol;
    }



    function releasesAtLock(uint8 kind, bool needsProof) internal pure returns (bool) {
        return kind == STEP_UPFRONT && !needsProof;
    }

    function proofInitial(bool needsProof) internal pure returns (uint8) {
        return needsProof ? PROOF_WAITING : PROOF_NONE;
    }

    function proofView(uint8 state, int256 ends, int256 now_) internal pure returns (uint8) {
        if (state == PROOF_NONE) return VIEW_NONE;
        if (state == PROOF_SUBMITTED || state == PROOF_RESUBMITTED) return now_ >= ends ? VIEW_ARMED : VIEW_OPEN;
        if (state == PROOF_OBJECTED) return VIEW_OBJECTED;
        return VIEW_WAITING;
    }


    function checkSubmit(uint8 state, bool released, int256 now_, int256 expiry) internal pure returns (uint8 err, uint8 next, int256 ends) {
        if (released) return (De.E_DONE, 0, 0);
        if (now_ >= expiry) return (De.E_EXPIRED, 0, 0);
        if (state == PROOF_NONE) return (E_PROOF_NOT_REQUIRED, 0, 0);
        if (state == PROOF_WAITING) next = PROOF_SUBMITTED;
        else if (state == PROOF_OBJECTED) next = PROOF_RESUBMITTED;
        else return (E_PROOF_STATE, 0, 0);
        ends = now_ > type(int64).max - PROOF_WINDOW_SECS ? int256(type(int64).max) : now_ + PROOF_WINDOW_SECS;
    }

    function checkObject(uint8 state, int256 ends, bool released, int256 now_) internal pure returns (uint8 err, uint8 next) {
        if (released) return (De.E_DONE, 0);
        if (state == PROOF_NONE) return (E_PROOF_NOT_REQUIRED, 0);
        if (state == PROOF_RESUBMITTED) return (E_NO_OBJECTION_LEFT, 0);
        if (state == PROOF_SUBMITTED) return now_ < ends ? (0, PROOF_OBJECTED) : (E_WINDOW_CLOSED, 0);
        return (E_PROOF_STATE, 0);
    }


    function refPresent(bool[3] memory bound) internal pure returns (bool[3] memory p) {
        if (bound[0]) p = bound;
    }

    function splitRelease(uint256 amount, uint256 feeBps, uint256 agencyBps, bool[3] memory present) internal pure returns (uint8 err, Release memory r) {
        if (agencyBps > AGENCY_BPS_MAX) return (E_AGENCY, r);
        bool ok;
        uint256 rest;
        (ok, r.fee, rest) = Df.dealFee(amount, feeBps);
        if (!ok) return (De.E_OVERFLOW, r);
        (, r.agency, r.kol) = Df.dealFee(rest, agencyBps);
        uint256[3] memory bps = [REF_BPS_1, REF_BPS_2, REF_BPS_3];
        uint256 left = r.fee;
        for (uint256 i; i < 3; ++i) {
            if (!present[i]) continue;
            uint256 s = r.fee * bps[i] / 10_000;
            if (s > left) s = left;
            r.refs[i] = s;
            left -= s;
        }
        r.feeRest = left;
    }


    function buyVolume(uint256 gross, uint256 refund) internal pure returns (uint256) {
        return gross > refund ? gross - refund : 0;
    }


    function refVolumeAdd(uint256 counter, uint256 volume) internal pure returns (uint256) {
        uint256 cap = type(uint128).max;
        if (counter >= cap || volume >= cap - counter) return cap;
        return counter + volume;
    }

    function volumeSince(uint256 now_, uint256 atLock) internal pure returns (uint256) {
        return now_ > atLock ? now_ - atLock : 0;
    }

    function checkOpenV3(uint8[] memory kinds, uint256[] memory targets, uint256[] memory amounts, uint256 agencyBps, bool hasAgency, int256 now_, int256 expiry)
        internal
        pure
        returns (uint8 err, uint256 total)
    {
        uint256 n = kinds.length;
        if (n == 0 || n > De.STEPS_MAX || targets.length != n || amounts.length != n) return (De.E_STEPS, 0);
        uint256 lastM;
        uint256 lastV;
        bool upfront;
        for (uint256 i; i < n; ++i) {
            uint256 t = targets[i];
            if (amounts[i] == 0) return (De.E_STEPS, 0);
            uint8 k = kinds[i];
            if (k == STEP_MCAP && t > lastM) lastM = t;
            else if (k == STEP_VOLUME && t > lastV) lastV = t;
            else if (k == STEP_UPFRONT && t == 0 && !upfront) upfront = true;
            else return (De.E_STEPS, 0);
            total += amounts[i];
            if (total > type(uint128).max) return (De.E_STEPS, 0);
        }
        if (hasAgency != (agencyBps != 0) || agencyBps > AGENCY_BPS_MAX) return (E_AGENCY, 0);
        if (now_ > type(int64).max - De.MIN_LIFE_SECS || expiry < now_ + De.MIN_LIFE_SECS) return (De.E_EXPIRY, 0);
        return (0, total);
    }

    function checkArmV3(uint8 kind, bool released, int256 armedAt, int256 now_, int256 expiry, uint256 value, uint256 target) internal pure returns (uint8) {
        if (kind != STEP_MCAP && kind != STEP_VOLUME) return De.E_STEPS;
        return De.checkArm(released, armedAt, now_, expiry, value, target);
    }

    struct ReleaseIn {
        uint8 kind;
        bool released;
        int256 armedAt;
        uint8 proof;
        int256 proofEnds;
        int256 now_;
        int256 expiry;
        uint256 value;
        uint256 target;
        uint256 amount;
        uint256 feeBps;
        uint256 agencyBps;
        bool[3] present;
    }

    function checkReleaseV3(ReleaseIn memory a) internal pure returns (uint8 err, Release memory r) {
        if (a.released) return (De.E_DONE, r);
        if (a.now_ >= a.expiry) return (De.E_EXPIRED, r);
        if (a.kind > STEP_UPFRONT) return (De.E_STEPS, r);
        uint8 pv = proofView(a.proof, a.proofEnds, a.now_);
        if (pv != VIEW_NONE && pv != VIEW_ARMED) return (E_NOT_PROVEN, r);
        if (a.kind != STEP_UPFRONT) {
            if (a.armedAt == 0) return (De.E_NOT_ARMED, r);
            int256 due = a.armedAt > type(int64).max - De.ARM_SECS ? int256(type(int64).max) : a.armedAt + De.ARM_SECS;
            if (a.now_ < due) return (De.E_TOO_SOON, r);
            if (a.value < a.target) return (De.E_TARGET, r);
        }
        return splitRelease(a.amount, a.feeBps, a.agencyBps, a.present);
    }
}
