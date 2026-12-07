// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {FloorWideV2 as W} from "./FloorWideV2.sol";






library FloorOfficeV2 {
    uint256 internal constant MEMBERS_MAX = 50;

    uint256 internal constant MEMBERS_CEIL = 10_000;

    uint256 internal constant MERGE_PAGE = 25;
    uint256 internal constant POSITIONS_MAX = 6;
    uint256 internal constant SHARE_MAX_BPS = 10_000;

    uint256 private constant U128 = type(uint128).max;


    uint8 internal constant E_NOT_MEMBER = 1;
    uint8 internal constant E_NOT_CONTROLLER = 2;
    uint8 internal constant E_FULL = 3;
    uint8 internal constant E_ALREADY_MEMBER = 4;
    uint8 internal constant E_SHARE_SUM = 5;
    uint8 internal constant E_OVER_SHARE = 6;
    uint8 internal constant E_NO_CASH = 7;
    uint8 internal constant E_POSITIONS = 8;
    uint8 internal constant E_ZERO_AMOUNT = 9;
    uint8 internal constant E_ZERO_UNITS = 10;
    uint8 internal constant E_ZERO_VALUE = 11;
    uint8 internal constant E_NOT_HELD = 12;
    uint8 internal constant E_MERGE_SIZE = 13;
    uint8 internal constant E_NOT_MERGEABLE = 14;
    uint8 internal constant E_MERGE_MISMATCH = 15;
    uint8 internal constant E_NOT_SELLER = 16;
    uint8 internal constant E_WRONG_QUOTE = 17;
    uint8 internal constant E_CONTROLLER_LEAVES = 18;
    uint8 internal constant E_SLIPPAGE = 19;
    uint8 internal constant E_OVERFLOW = 20;
    uint8 internal constant E_OFFICE_EXISTS = 21;
    uint8 internal constant E_MERGE_LOCKED = 22;
    uint8 internal constant E_NO_MERGE = 23;


    function poolValue(uint256 cash, uint256[] memory values) internal pure returns (uint8 err, uint256 v) {
        v = cash;
        for (uint256 i; i < values.length; ++i) {
            v += values[i];
            if (v > U128) return (E_OVERFLOW, 0);
        }
        if (v > U128) return (E_OVERFLOW, 0);
    }


    function mintUnits(uint256 d, uint256 unitsTotal, uint256 value) internal pure returns (uint8 err, uint256 m) {
        if (d == 0) return (E_ZERO_AMOUNT, 0);
        if (unitsTotal == 0) return (0, d);
        if (value == 0) return (E_ZERO_VALUE, 0);
        m = W.mulDiv(d, unitsTotal, value, false);
        if (m > U128) return (E_OVERFLOW, 0);
        if (m == 0) return (E_ZERO_UNITS, 0);
    }


    function slice(uint256 x, uint256 units, uint256 unitsTotal) internal pure returns (uint8 err, uint256 s) {
        if (unitsTotal == 0) return (E_ZERO_UNITS, 0);
        if (units > unitsTotal) return (E_NOT_HELD, 0);
        s = W.mulDiv(x, units, unitsTotal, false);
    }


    function leaveSlices(uint256 cash, uint256[] memory tokens, uint256 units, uint256 unitsTotal)
        internal
        pure
        returns (uint8 err, uint256 cashOut, uint256[] memory out)
    {
        if (tokens.length > POSITIONS_MAX) return (E_POSITIONS, 0, out);
        (err, cashOut) = slice(cash, units, unitsTotal);
        if (err != 0) return (err, 0, out);
        out = new uint256[](tokens.length);
        for (uint256 i; i < tokens.length; ++i) {
            (err, out[i]) = slice(tokens[i], units, unitsTotal);
            if (err != 0) return (err, 0, out);
        }
    }


    function costRelease(uint256 cost, uint256 tokens, uint256 part) internal pure returns (uint8 err, uint256 r) {
        if (part > tokens) return (E_NOT_HELD, 0);
        if (part == tokens) return (0, tokens == 0 ? 0 : cost);
        r = W.mulDiv(cost, part, tokens, false);
    }


    function checkSetShare(uint256 shareSum, uint256 old, uint256 new_) internal pure returns (uint8 err, uint256 s) {
        if (old > shareSum) return (E_OVERFLOW, 0);
        if (new_ > SHARE_MAX_BPS) return (E_SHARE_SUM, 0);
        s = shareSum - old + new_;
        if (s > SHARE_MAX_BPS) return (E_SHARE_SUM, 0);
    }


    function spendLimit(uint256 shareBps, uint256 value) internal pure returns (uint8 err, uint256 lim) {
        lim = W.mulDiv(value, shareBps, SHARE_MAX_BPS, false);
        if (lim > U128) return (E_OVERFLOW, 0);
    }


    function checkBuy(uint256 shareBps, uint256 openCost, uint256 gross, uint256 cash, uint256 value) internal pure returns (uint8) {
        if (gross == 0) return E_ZERO_AMOUNT;
        if (gross > cash) return E_NO_CASH;
        (uint8 err, uint256 lim) = spendLimit(shareBps, value);
        if (err != 0) return err;
        uint256 c = openCost + gross;
        if (c > U128 || c > lim) return E_OVER_SHARE;
        return 0;
    }


    function checkPositions(uint256 n, bool new_) internal pure returns (uint8) {
        return new_ && n >= POSITIONS_MAX ? E_POSITIONS : 0;
    }

    function checkAddMember(uint256 n, uint256 cap) internal pure returns (uint8) {
        return n >= cap ? E_FULL : 0;
    }



    function checkMerge(uint256 nA, uint256 capA, uint256 nB, uint256 capB, uint256 posA, uint256 posB) internal pure returns (uint8 err, uint256 cap) {
        if (capA == 0 || capA != capB || nA != capA || nB != capB) return (E_MERGE_SIZE, 0);
        cap = capA + capB;
        if (cap > MEMBERS_CEIL) return (E_NOT_MERGEABLE, 0);
        if (posA + posB > POSITIONS_MAX) return (E_POSITIONS, 0);
    }





    function checkMergeValue(uint256 unitsFrom, uint256 valueFrom, uint256 unitsTo, uint256 valueTo) internal pure returns (uint8 err) {
        if (unitsFrom > U128 || valueFrom > U128 || unitsTo > U128 || valueTo > U128) return E_OVERFLOW;
        if (unitsTo > 0 && valueTo == 0) return E_ZERO_VALUE;
        uint256 all;
        (err, all) = mergeUnits(unitsFrom, unitsFrom, valueFrom, unitsTo, valueTo);
        if (err != 0) return err;
        if (unitsTo + all > U128) return E_OVERFLOW;
    }


    function checkUnlocked(bool merging) internal pure returns (uint8) {
        return merging ? E_MERGE_LOCKED : 0;
    }



    function mergeStep(uint256 capB, uint256 left)
        internal
        pure
        returns (uint8 err, uint256 moved, uint256 shareFrom, uint256 leftAfter, bool last)
    {
        if (left == 0 || left > capB) return (E_NO_MERGE, 0, 0, 0, false);
        moved = left < MERGE_PAGE ? left : MERGE_PAGE;
        (shareFrom, leftAfter, last) = (capB - left, left - moved, left == moved);
    }


    function mergeSteps(uint256 nB) internal pure returns (uint256) {
        return (nB + MERGE_PAGE - 1) / MERGE_PAGE;
    }



    function mergeUnits(uint256 units, uint256 uFrom, uint256 vFrom, uint256 uTo, uint256 vTo) internal pure returns (uint8 err, uint256 m) {
        if (units > uFrom) return (E_NOT_HELD, 0);
        if (uTo == 0) return (0, units);
        if (vTo == 0) return (E_ZERO_VALUE, 0);
        if (units == 0 || vFrom == 0) return (0, 0);
        m = W.mulDiv(units * vFrom, uTo, uFrom * vTo, false);
        if (m > U128) return (E_OVERFLOW, 0);
    }
}
