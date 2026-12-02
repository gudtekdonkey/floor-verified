// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {Math} from "@openzeppelin/contracts/utils/math/Math.sol";
import {FloorWideV2 as Wd} from "./FloorWideV2.sol";




library FloorSqrtV2 {
    uint256 internal constant FRAC = 72;
    uint256 internal constant ONE = 1 << 72;
    uint256 internal constant SQRT_TAIL_END = 1 << 127;
    uint256 private constant U128 = type(uint128).max;

    function _fit(uint256 v) private pure returns (bool, uint256) {
        return v > U128 ? (false, 0) : (true, v);
    }


    function moneyBetween(uint256 l, uint256 a, uint256 b, bool up) internal pure returns (bool, uint256) {
        if (b < a) return (false, 0);
        return _fit(Wd.mulShr(l, b - a, FRAC, up));
    }


    function tokensBetween(uint256 l, uint256 a, uint256 b, bool up) internal pure returns (bool, uint256) {
        if (a == 0 || b < a) return (false, 0);
        uint256 t = Wd.mulDiv(l * (b - a), ONE, b, up);
        return _fit(Wd.divR(t, a, up));
    }


    function sqrtAfterMoney(uint256 l, uint256 p, uint256 money) internal pure returns (bool, uint256) {
        if (l == 0) return (false, 0);
        (bool ok, uint256 dp) = _fit(Wd.mulDiv(money, ONE, l, false));
        if (!ok) return (false, 0);
        return _fit(p + dp);
    }


    function sqrtAfterTokens(uint256 l, uint256 p, uint256 tokens) internal pure returns (bool, uint256) {
        if (l > U128 || p > U128 || tokens > U128) return (false, 0);
        uint256 tp = tokens * p;
        uint256 den;
        unchecked {
            den = (l << FRAC) + tp;
        }
        if (den < tp || den == 0) return (false, 0);
        return _fit(Wd.mulDiv(l * p, ONE, den, true));
    }


    function sqrtAfterBuyingTokens(uint256 l, uint256 p, uint256 tokens) internal pure returns (bool, uint256) {
        if (l > U128 || p > U128 || tokens > U128) return (false, 0);
        uint256 tp = tokens * p;
        uint256 lq = l << FRAC;
        if (tp >= lq) return (false, 0);
        uint256 den = lq - tp;
        uint256 lp = l * p;

        if (lp >> 56 >= den) return (false, 0);
        return _fit(Wd.mulDiv(lp, ONE, den, true));
    }


    function liquidityForTokens(uint256 a, uint256 b, uint256 tokens) internal pure returns (bool, uint256) {
        if (b <= a) return (false, 0);
        return _fit(Wd.mulDiv(tokens * a, b, (b - a) << FRAC, false));
    }


    function liquidityForMoney(uint256 a, uint256 b, uint256 money) internal pure returns (bool, uint256) {
        if (b <= a) return (false, 0);
        return _fit(Wd.mulDiv(money, ONE, b - a, false));
    }


    function flatTokensForMoney(uint256 s, uint256 money, bool up) internal pure returns (bool, uint256) {
        if (s == 0) return (false, 0);


        if (money >= (1 << 112) && s < (money >> 112) + 1) return (false, 0);
        uint256 t = Wd.mulDiv(money, ONE * ONE, s, up);
        return _fit(Wd.divR(t, s, up));
    }


    function flatMoneyForTokens(uint256 s, uint256 tokens, bool up) internal pure returns (bool, uint256) {
        return _fit(Wd.mulShr(tokens * s, s, 2 * FRAC, up));
    }


    function sqrtOfRatio(uint256 money, uint256 tokens) internal pure returns (bool, uint256) {
        if (tokens == 0 || money >= (1 << 112)) return (false, 0);
        return (true, Math.sqrt((money << 144) / tokens));
    }


    function sqrtScaleDownBps(uint256 s, uint256 bps) internal pure returns (bool, uint256) {
        if (bps > 10_000) return (false, 0);
        uint256 k = Math.sqrt(((10_000 - bps) << 144) / 10_000);
        return _fit(Wd.mulShr(s, k, FRAC, false));
    }


    function priceX64(uint256 s) internal pure returns (uint256) {
        uint256 v = (s * s) >> 80;
        return v > U128 ? U128 : v;
    }
}
