// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {Math} from "@openzeppelin/contracts/utils/math/Math.sol";





library FloorBookMath {

    uint256 internal constant Q = 1 << 72;

    uint256 internal constant SQRT_TAIL_END = 1 << 127;

    error PriceOrder();
    error ZeroLiquidity();
    error SqrtRange();


    function liquidityForTokens(uint256 a, uint256 b, uint256 tokens) internal pure returns (uint256) {
        if (a >= b) revert PriceOrder();
        return Math.mulDiv(Math.mulDiv(tokens, a, b - a), b, Q);
    }


    function tokensBetween(uint256 L, uint256 a, uint256 b, bool roundUp) internal pure returns (uint256) {
        if (a > b) revert PriceOrder();
        if (a == b) return 0;
        Math.Rounding r = roundUp ? Math.Rounding.Ceil : Math.Rounding.Floor;

        return Math.mulDiv(Math.mulDiv(L, b - a, b, r), Q, a, r);
    }


    function quoteBetween(uint256 L, uint256 a, uint256 b, bool roundUp) internal pure returns (uint256) {
        if (a > b) revert PriceOrder();
        return Math.mulDiv(L, b - a, Q, roundUp ? Math.Rounding.Ceil : Math.Rounding.Floor);
    }



    function buyStep(uint256 L, uint256 cur, uint256 top, uint256 quoteIn)
        internal
        pure
        returns (uint256 newSqrt, uint256 quoteUsed, uint256 tokensOut)
    {
        if (L == 0) revert ZeroLiquidity();
        uint256 need = quoteBetween(L, cur, top, true);
        if (quoteIn >= need) {
            newSqrt = top;
            quoteUsed = need;
        } else {
            newSqrt = cur + Math.mulDiv(quoteIn, Q, L);
            quoteUsed = quoteBetween(L, cur, newSqrt, true);
            if (quoteUsed > quoteIn) quoteUsed = quoteIn;
        }
        tokensOut = tokensBetween(L, cur, newSqrt, false);
    }



    function sellStep(uint256 L, uint256 cur, uint256 bottom, uint256 tokensIn)
        internal
        pure
        returns (uint256 newSqrt, uint256 tokensUsed, uint256 quoteOut)
    {
        if (L == 0) revert ZeroLiquidity();
        uint256 need = tokensBetween(L, bottom, cur, true);
        if (tokensIn >= need) {
            newSqrt = bottom;
            tokensUsed = need;
        } else {

            uint256 lq = L * Q;
            newSqrt = Math.mulDiv(lq, cur, lq + tokensIn * cur, Math.Rounding.Ceil);
            if (newSqrt < bottom) newSqrt = bottom;
            tokensUsed = tokensBetween(L, newSqrt, cur, true);
            if (tokensUsed > tokensIn) tokensUsed = tokensIn;
        }
        quoteOut = quoteBetween(L, newSqrt, cur, false);
    }


    function sqrtOfRatio(uint256 money, uint256 tokens) internal pure returns (uint256 s) {
        if (tokens == 0) revert ZeroLiquidity();
        s = Math.sqrt(Math.mulDiv(money, Q * Q, tokens));
        if (s > SQRT_TAIL_END) revert SqrtRange();
    }


    function flatTokensFor(uint256 quoteIn, uint256 sqrtF) internal pure returns (uint256) {
        return Math.mulDiv(Math.mulDiv(quoteIn, Q, sqrtF), Q, sqrtF);
    }


    function flatQuoteFor(uint256 tokensIn, uint256 sqrtF, uint256 F) internal pure returns (uint256 q) {
        q = Math.mulDiv(Math.mulDiv(tokensIn, sqrtF, Q), sqrtF, Q);
        if (q > F) q = F;
    }


    function priceX64(uint256 sqrtP) internal pure returns (uint256) {
        return (sqrtP * sqrtP) >> 80;
    }



    function priceE36(uint256 sqrtP) internal pure returns (uint256) {
        return Math.mulDiv(sqrtP * sqrtP, 1e42, 1 << 144);
    }
}
