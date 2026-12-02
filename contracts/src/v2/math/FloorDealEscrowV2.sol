// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {FloorWideV2 as W} from "./FloorWideV2.sol";
import {FloorDealFeeV2 as Df} from "./FloorDealFeeV2.sol";




library FloorDealEscrowV2 {
    uint256 internal constant STEPS_MAX = 8;
    int256 internal constant ARM_SECS = 3_600;
    int256 internal constant MIN_LIFE_SECS = 86_400;
    uint16 internal constant FEE_BPS = 1_000;

    uint8 internal constant E_STEPS = 1;
    uint8 internal constant E_EXPIRY = 2;
    uint8 internal constant E_TARGET = 3;
    uint8 internal constant E_NOT_ARMED = 4;
    uint8 internal constant E_TOO_SOON = 5;
    uint8 internal constant E_DONE = 6;
    uint8 internal constant E_EXPIRED = 7;
    uint8 internal constant E_NOT_EXPIRED = 8;
    uint8 internal constant E_OVERFLOW = 9;


    function marketCap(uint256 sqrtP, uint256 supply) internal pure returns (bool ok, uint256 mcap) {
        uint256 v = W.mulShr(sqrtP * sqrtP, supply, 144, false);
        if (v > type(uint128).max) return (false, 0);
        return (true, v);
    }

    function checkOpen(uint256[] memory targets, uint256[] memory amounts, int256 now_, int256 expiry) internal pure returns (uint8 err, uint256 total) {
        uint256 n = targets.length;
        if (n == 0 || n > STEPS_MAX || amounts.length != n) return (E_STEPS, 0);
        for (uint256 i; i < n; ++i) {
            if (targets[i] == 0 || amounts[i] == 0 || (i > 0 && targets[i] <= targets[i - 1])) return (E_STEPS, 0);
            total += amounts[i];
            if (total > type(uint128).max) return (E_STEPS, 0);
        }
        if (now_ > type(int64).max - MIN_LIFE_SECS || expiry < now_ + MIN_LIFE_SECS) return (E_EXPIRY, 0);
        return (0, total);
    }

    function checkArm(bool released, int256 armedAt, int256 now_, int256 expiry, uint256 mcap, uint256 target) internal pure returns (uint8) {
        if (released || armedAt != 0) return E_DONE;
        if (now_ >= expiry) return E_EXPIRED;
        if (mcap < target) return E_TARGET;
        return 0;
    }

    function checkRelease(bool released, int256 armedAt, int256 now_, int256 expiry, uint256 mcap, uint256 target, uint256 amount) internal pure returns (uint8 err, uint256 fee, uint256 kol) {
        if (released) return (E_DONE, 0, 0);
        if (now_ >= expiry) return (E_EXPIRED, 0, 0);
        if (armedAt == 0) return (E_NOT_ARMED, 0, 0);

        int256 due = armedAt > type(int64).max - ARM_SECS ? int256(type(int64).max) : armedAt + ARM_SECS;
        if (now_ < due) return (E_TOO_SOON, 0, 0);
        if (mcap < target) return (E_TARGET, 0, 0);
        bool ok;
        (ok, fee, kol) = Df.dealFee(amount, FEE_BPS);
        if (!ok) return (E_OVERFLOW, 0, 0);
        return (0, fee, kol);
    }

    function checkRefund(uint8 released, bool refunded, uint256[] memory amounts, int256 now_, int256 expiry) internal pure returns (uint8 err, uint256 back) {
        if (refunded) return (E_DONE, 0);
        if (now_ < expiry) return (E_NOT_EXPIRED, 0);
        uint256 n = amounts.length < STEPS_MAX ? amounts.length : STEPS_MAX;
        for (uint256 i; i < n; ++i) {
            if (released & (uint8(1) << i) == 0) {
                back += amounts[i];
                if (back > type(uint128).max) return (E_OVERFLOW, 0);
            }
        }
        if (back == 0) return (E_DONE, 0);
        return (0, back);
    }

    uint8 internal constant CANCEL_BY_LAUNCHER = 1;
    uint8 internal constant CANCEL_BY_KOL = 2;



    function checkCancel(uint8 agreed, uint8 by, uint8 released, bool refunded, uint256[] memory amounts) internal pure returns (uint8 err, uint8 agreedOut, uint256 back) {
        if (by != CANCEL_BY_LAUNCHER && by != CANCEL_BY_KOL) return (E_STEPS, 0, 0);
        if (refunded || agreed & by != 0) return (E_DONE, 0, 0);
        agreedOut = agreed | by;
        if (agreedOut != CANCEL_BY_LAUNCHER | CANCEL_BY_KOL) return (0, agreedOut, 0);
        uint256 n = amounts.length < STEPS_MAX ? amounts.length : STEPS_MAX;
        for (uint256 i; i < n; ++i) {
            if (released & (uint8(1) << i) == 0) {
                back += amounts[i];
                if (back > type(uint128).max) return (E_OVERFLOW, 0, 0);
            }
        }
        if (back == 0) return (E_DONE, 0, 0);
        return (0, agreedOut, back);
    }
}
