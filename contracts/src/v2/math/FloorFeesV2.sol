// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {FloorFixed} from "../../libraries/FloorFixed.sol";
import {FloorWideV2 as Wd} from "./FloorWideV2.sol";



library FloorFeesV2 {
    uint256 internal constant PPM = 1_000_000;
    uint256 private constant ONE = 1 << 64;


    uint32 internal constant PREGRAD_PLATFORM_PPM = 4_000;
    uint32 internal constant PREGRAD_FLOOR_PPM = 1_000;


    function pregrad() internal pure returns (uint32[5] memory f) {
        (f[2], f[3]) = (PREGRAD_PLATFORM_PPM, PREGRAD_FLOOR_PPM);
    }



    function ratesAt(
        bool graduated,
        bool own,
        uint32[5] memory end,
        uint32[5] memory start,
        uint256 sqrtA,
        uint256 sqrtB,
        uint256 sqrtP
    ) internal pure returns (uint32[5] memory) {
        if (!graduated && !own) return pregrad();
        return ppmAt(end, start, sqrtA, sqrtB, sqrtP);
    }




    function ppmAt(uint32[5] memory end, uint32[5] memory start, uint256 sqrtA, uint256 sqrtB, uint256 sqrtP)
        internal
        pure
        returns (uint32[5] memory f)
    {
        if (sqrtB == 0 || sqrtP >= sqrtB) return end;
        if (sqrtP <= sqrtA) return start;
        return _curve(end, start, _lg(sqrtA), _lg(sqrtB), _lg(sqrtP));
    }



    function ppmAtMemo(uint32[5] memory end, uint32[5] memory start, uint256 sqrtA, uint256 sqrtB, uint256 sqrtP, Acc memory a)
        internal
        pure
        returns (uint32[5] memory)
    {
        if (sqrtB == 0 || sqrtP >= sqrtB) return end;
        if (sqrtP <= sqrtA) return start;
        if (a.memo & 1 == 0) (a.la, a.lb, a.memo) = (_lg(sqrtA), _lg(sqrtB), a.memo | 1);
        if (a.memo & 2 == 0 || a.lastP != sqrtP) (a.lastP, a.lastL, a.memo) = (sqrtP, _lg(sqrtP), a.memo | 2);
        return _curve(end, start, a.la, a.lb, a.lastL);
    }


    function _curve(uint32[5] memory end, uint32[5] memory start, uint256 la, uint256 lb, uint256 lp)
        private
        pure
        returns (uint32[5] memory f)
    {
        uint256 w;
        if (lb > la) {
            w = Wd.mulDiv(lb > lp ? lb - lp : 0, ONE, lb - la, false);
            if (w > ONE) w = ONE;
        }
        for (uint256 i; i < 5; ++i) {
            uint256 x = uint256(start[i]) * w + uint256(end[i]) * (ONE - w);
            f[i] = uint32((x + ONE - 1) >> 64);
        }
    }


    function cheaper(uint32[5] memory a, uint32[5] memory b) internal pure returns (uint32[5] memory f) {
        for (uint256 i; i < 5; ++i) f[i] = a[i] < b[i] ? a[i] : b[i];
    }




    struct Acc {
        uint32[5] pre;
        uint256[5] whole;
        uint256[5] rem;

        uint256 memo;
        uint256 la;
        uint256 lb;
        uint256 lastP;
        uint256 lastL;
    }

    function newAcc(uint32[5] memory pre) internal pure returns (Acc memory a) {
        a.pre = pre;
    }


    function add(Acc memory a, uint256 q, uint32[5] memory at) internal pure {
        (uint256 qh, uint256 ql) = (q / PPM, q % PPM);
        for (uint256 i; i < 5; ++i) {
            uint256 r = a.pre[i] < at[i] ? a.pre[i] : at[i];
            uint256 lo = ql * r;
            uint256 rem = a.rem[i] + lo % PPM;
            a.whole[i] += qh * r + lo / PPM + rem / PPM;
            a.rem[i] = rem % PPM;
        }
    }


    function accLegs(Acc memory a) internal pure returns (uint256[5] memory f, uint256 total) {
        for (uint256 i; i < 5; ++i) {
            f[i] = a.whole[i] + (a.rem[i] > 0 ? 1 : 0);
            total += f[i];
        }
    }


    function _lg(uint256 x) private pure returns (uint256) {
        return x == 0 ? 0 : FloorFixed.log2X64(x);
    }

    function legs(uint256 net, uint32[5] memory ppm) internal pure returns (uint256[5] memory f, uint256 total) {
        for (uint256 i; i < 5; ++i) {
            f[i] = (net * ppm[i] + PPM - 1) / PPM;
            total += f[i];
        }
    }


    function grossForNet(uint256 net, uint32[5] memory ppm) internal pure returns (uint256 g) {
        g = net;
        for (uint256 i; i < 5; ++i) {
            g += (net * ppm[i] + PPM - 1) / PPM;
        }
    }



    function netFromGross(uint256 gross, uint32[5] memory ppm) internal pure returns (uint256 net) {
        uint256 sum = uint256(ppm[0]) + ppm[1] + ppm[2] + ppm[3] + ppm[4];
        net = gross * PPM / (PPM + sum);
        while (net < gross && grossForNet(net + 1, ppm) <= gross) ++net;
        while (net > 0 && grossForNet(net, ppm) > gross) --net;
    }
}
