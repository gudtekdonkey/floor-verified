// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {FloorBookStorage as S} from "../storage/FloorBookStorage.sol";
import {FloorBookTypes as T} from "../FloorBookTypes.sol";
import {FloorSupplyV2 as Sup} from "../math/FloorSupplyV2.sol";
import {FloorBookWalk as W} from "../engines/book/FloorBookWalk.sol";
import {FloorBookStore as St} from "../engines/book/FloorBookStore.sol";
import {IFloorTokenV2} from "../engines/FloorCreditV2.sol";
import {IFloorAmm} from "../../interfaces/IFloorAmm.sol";
import {FloorBookMath as M} from "../math/FloorBookMath.sol";



library FloorBookViews {
    function book(uint256 id) internal view returns (T.LaunchBook memory b) {
        S.LaunchV2 storage l = S.layout().launches[id];
        b.sqrtP = l.sqrtP;
        b.sqrtF = l.sqrtF;
        b.f = l.f;
        uint256 nb = l.bandMoney.length;
        b.bandMoney = new uint128[](nb);
        b.bandTokens = new uint64[](nb);
        b.bandF = new uint128[](nb);
        b.bandFClaim = new uint128[](nb);
        for (uint256 i; i < nb; ++i) {
            b.bandMoney[i] = l.bandMoney[i];
            b.bandTokens[i] = l.bandTokens[i];
            b.bandF[i] = l.bandF[i];
            b.bandFClaim[i] = l.bandFClaim[i];
        }
        b.bandEdge = new uint128[](l.bandEdge.length);
        for (uint256 i; i < l.bandEdge.length; ++i) {
            b.bandEdge[i] = l.bandEdge[i];
        }
        b.nC = l.nC;
        b.ckAtF = l.ckAtF;
        b.ckFloorTokens = l.ckFloorTokens;
        b.kAtF = l.kpot.kAtF;
        b.kFloorTokens = l.kpot.kFloorTokens;
        b.kpot = l.kpot.on;
        b.kKept = l.kpot.kKept;
        uint256 n = l.nRanges;
        b.nRanges = uint8(n);

        uint256 t = l.data != address(0) ? St.tailWords(l) : 0;
        for (uint256 i; i < n; ++i) {
            (uint256 sa, uint256 sb, uint256 tk) = St.rec(l, i);

            uint256 ask = l.rngAskLeft[i];
            if (l.data != address(0)) ask = tk - ask;
            b.ranges[i] = T.BookRange({
                sqrtA: uint128(sa),
                sqrtB: uint128(sb),
                tokens: uint64(tk),
                askLeft: uint64(ask),
                back: l.rngBack[i],
                place: l.rngPlace[i],
                thetaBps: t == 0 ? l.rngTheta[i] : uint16(_el(t, St.T_THETA, 16, i)),
                psiBps: t == 0 ? l.rngPsi[i] : uint16(_el(t, St.T_PSI, 16, i)),
                kind: t == 0 ? l.rngKind[i] : uint8(_el(t, St.T_KIND, 8, i)),
                class_: l.rngClass[i]
            });
        }
        b.sqrtLMax = l.sqrtLMax;
        b.floorTokens = l.floorTokens;
        b.nBands = l.nBands;
        b.graduated = l.graduated != 0;
        b.feePpm = l.feePpm;
    }


    function _el(uint256 t, uint256 w, uint256 bits, uint256 i) private pure returns (uint256 v) {
        assembly ("memory-safe") {
            let at := mul(i, bits)
            v := and(shr(and(at, 255), mload(add(t, shl(5, add(w, shr(8, at)))))), sub(shl(bits, 1), 1))
        }
    }

    function milestones(uint256 id) internal view returns (T.LaunchMs memory v) {
        S.LaunchV2 storage l = S.layout().launches[id];
        for (uint256 i; i < 4; ++i) {
            v.booked[i] = l.msBooked[i];
            v.paid[i] = l.msPaid[i];
        }
    }


    function holderBook(uint256 id) internal view returns (T.HolderBookV memory v) {
        address t = S.layout().launches[id].token;
        if (t == address(0)) return v;
        (v.index, v.wMatured, v.wPending, v.carry, v.dust) = IFloorTokenV2(t).bookState();
    }


    function bidMoney(uint256 id) internal view returns (uint256 v) {
        S.LaunchV2 storage l = S.layout().launches[id];
        v = l.f;
        for (uint256 i; i < l.nBands; ++i) v += l.bandMoney[i];
    }





    function circulating(uint256 id) internal view returns (uint256 sCirc, uint256 sBelow, uint256 dead) {
        S.LaunchV2 storage l = S.layout().launches[id];
        if (l.token == address(0)) return (0, 0, 0);
        W.Book memory b = St.load(l);
        dead = l.deadTokens;
        bool ok;
        (ok, sCirc) = Sup.circulating(l.supply, 0, W.forSale(b), W.boughtBack(b), dead);
        if (!ok) sCirc = 0;
        sBelow = sCirc;
    }







    function launchView(uint256 id) internal view returns (IFloorAmm.LaunchView memory v) {
        S.LaunchV2 storage l = S.layout().launches[id];
        if (l.token == address(0)) revert IFloorAmm.UnknownLaunch();
        uint256 k = 1e12;
        S.RewardsV2 storage r = S.layout().rewards[id];
        v.token = l.token;
        v.quote = l.quote;
        v.creator = l.creator;
        v.presetId = l.presetId;
        v.presetVersion = l.presetVersion;
        v.presetHash = l.presetHash;
        v.graduated = l.graduated != 0;
        v.createdAt = l.createdAt;
        v.createdBlock = l.createdBlock;
        v.creatorUnlockAt = l.creatorUnlockAt;
        v.supply = uint256(l.supply) * k;
        (uint256 sc,,) = circulating(id);
        v.sOut = sc * k;
        v.creatorLocked = uint256(r.teamBuyOwed) * k;

        W.Book memory bk = St.load(l);
        (v.floor, v.cushion) = (W.fOwn(bk), W.ckMoney(bk));
        v.p0X64 = M.priceX64(l.sqrtP0) / k;
        v.priceX64 = M.priceX64(l.sqrtP) / k;
        v.floorX64 = M.priceX64(l.sqrtF) / k;
        v.slotRateBps = r.slotRateBps;
    }


    function pricesE36(uint256 id) internal view returns (uint256 p0, uint256 price, uint256 floor) {
        S.LaunchV2 storage l = S.layout().launches[id];
        if (l.token == address(0)) revert IFloorAmm.UnknownLaunch();
        return (M.priceE36(l.sqrtP0), M.priceE36(l.sqrtP), M.priceE36(l.sqrtF));
    }

    function feeCurve(uint256 id) internal view returns (T.FeeCurve memory c) {
        S.LaunchV2 storage l = S.layout().launches[id];
        c.feeStartPpm = l.feeStartPpm;
        c.sqrtFeeA = l.sqrtFeeA;
        c.sqrtFeeB = l.sqrtFeeB;
    }
}
