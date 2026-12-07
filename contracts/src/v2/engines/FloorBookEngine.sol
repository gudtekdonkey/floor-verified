// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IFloorAmm} from "../../interfaces/IFloorAmm.sol";
import {IFloorBookEngine, KIND_TRADE, KIND_TEAM_SHARE} from "./IFloorBookEngine.sol";
import {FloorDealEscrowV3 as D3} from "../math/FloorDealEscrowV3.sol";
import {FloorRewards as Rw} from "../../libraries/FloorRewards.sol";
import {IFloorBookEvents} from "../FloorBookTypes.sol";
import {FloorBookStorage as S} from "../storage/FloorBookStorage.sol";
import {FloorSqrtV2 as Q} from "../math/FloorSqrtV2.sol";
import {FloorSupplyV2 as Sup} from "../math/FloorSupplyV2.sol";
import {FloorBookWalk as W} from "./book/FloorBookWalk.sol";
import {FloorBookStore as St} from "./book/FloorBookStore.sol";
import {IFloorBuyEngine, IFloorSellEngine, TradeAfter} from "./IFloorTradeEngines.sol";
import {FloorCreditV2 as Cr} from "./FloorCreditV2.sol";
import {FloorSlotV2 as Sl} from "../FloorSlotV2.sol";
import {FloorRoomHost} from "./book/FloorRoom.sol";







contract FloorBookEngine is IFloorBookEngine, IFloorBookEvents, FloorRoomHost {
    uint256 internal constant TOKEN_SCALE = 1e12;


    IFloorBuyEngine internal immutable buyEngine;
    IFloorSellEngine internal immutable sellEngine;

    constructor(IFloorBuyEngine buy_, IFloorSellEngine sell_) {
        buyEngine = buy_;
        sellEngine = sell_;
    }


    function relayBook(uint256 id) external returns (bool nothing) {
        _launch(id);
        nothing = abi.decode(_hop(address(sellEngine), abi.encodeCall(IFloorSellEngine.relayBook, (id))), (bool));
    }

    function _launch(uint256 id) internal view returns (S.LaunchV2 storage L) {
        L = S.layout().launches[id];
        if (L.token == address(0)) revert IFloorAmm.UnknownLaunch();
    }





    function _buy(uint256 id, uint256 gross, uint256 minTokensOut) internal returns (W.BookBuy memory, TradeAfter memory) {
        uint256 minT = (minTokensOut + TOKEN_SCALE - 1) / TOKEN_SCALE;
        W.BookBuy memory r =
            abi.decode(_hop(address(buyEngine), abi.encodeCall(IFloorBuyEngine.buy, (id, gross, minT, true))), (W.BookBuy));

        S.LaunchV2 storage L = S.layout().launches[id];
        return (r, St.summary(L, St.load(L)));
    }


    function _hop(address m, bytes memory data) internal returns (bytes memory ret) {
        bool ok;
        (ok, ret) = m.delegatecall(data);
        if (!ok) {
            assembly ("memory-safe") {
                revert(add(ret, 32), mload(ret))
            }
        }
    }




    function _payMs(uint256 id, S.LaunchV2 storage L, W.BookBuy memory r, TradeAfter memory b) internal {
        uint256[4] memory booked = r.split.booked;
        if (r.split.ms == 0) return;
        S.RewardsV2 storage R = S.layout().rewards[id];
        uint256 f0 = L.f;
        Cr.team(L, R, booked[0]);
        f0 = L.f - f0;
        (b.floor, b.bidMoney) = (b.floor + f0, b.bidMoney + f0);
        Cr.holder(id, L, R, booked[1]);
        if (booked[2] != 0) R.platformOwed = Cr.add(R.platformOwed, booked[2]);
        if (booked[3] != 0) R.cutOwed = Cr.add(R.cutOwed, booked[3]);
        for (uint256 i; i < 4; ++i) {
            L.msBooked[i] = Cr.add(L.msBooked[i], booked[i]);
            L.msPaid[i] = Cr.add(L.msPaid[i], booked[i]);
        }
    }

    function _buyOut(W.BookBuy memory r) internal pure returns (BuyOut memory) {
        return BuyOut({
            tokensOut: r.tokens * TOKEN_SCALE,
            spent: r.gross - r.refund,
            refund: r.refund,
            sqrtAfter: uint128(r.sqrtAfter),
            steps: uint8(r.steps),
            budgetHit: r.budgetHit,
            graduatedNow: r.graduatedNow
        });
    }

    function buy(uint256 id, uint256 gross, uint256 minTokensOut, address beneficiary, address payer, uint8 kind)
        external
        payable
        returns (BuyOut memory)
    {
        S.LaunchV2 storage L = _launch(id);
        (W.BookBuy memory r, TradeAfter memory b) = _buy(id, gross, minTokensOut);
        _payMs(id, L, r, b);
        S.Layout storage s = S.layout();
        s.held[L.quote] += r.gross - r.refund;
        if (beneficiary != address(this)) s.held[L.token] -= r.tokens * TOKEN_SCALE;
        address who = _who(beneficiary);
        (uint256 traderRef, uint256 creatorRef) = _creditFees(id, L, b, r.fees, who);
        if (kind == KIND_TRADE) _countRefVolume(id, who, r.gross, r.refund);
        _emitBuy(id, L, b, r, payer, beneficiary, traderRef, creatorRef, kind);
        return _buyOut(r);
    }

    function simBuy(uint256 id, uint256 gross, address) external payable returns (BuyOut memory) {
        return _simBuy(id, gross);
    }


    function _simBuy(uint256 id, uint256 gross) internal returns (BuyOut memory) {
        _launch(id);
        bytes memory ret = _hop(address(buyEngine), abi.encodeCall(IFloorBuyEngine.buy, (id, gross, 0, false)));
        W.BookBuy memory r = abi.decode(ret, (W.BookBuy));
        return _buyOut(r);
    }




    function _sell(uint256 id, uint256 tokensIn, uint256 minQuoteOut) internal returns (W.BookSell memory, TradeAfter memory) {
        if (tokensIn % TOKEN_SCALE != 0) revert IFloorAmm.BadArgument();
        bytes memory ret =
            _hop(address(sellEngine), abi.encodeCall(IFloorSellEngine.sell, (id, tokensIn / TOKEN_SCALE, minQuoteOut, true)));
        return abi.decode(ret, (W.BookSell, TradeAfter));
    }

    function _sellOut(W.BookSell memory r) internal pure returns (SellOut memory) {
        return SellOut({
            quoteOut: r.out,
            tokensTaken: (r.tokensIn - r.unfilled) * TOKEN_SCALE,
            unfilled: r.unfilled * TOKEN_SCALE,
            sqrtAfter: uint128(r.sqrtAfter),
            steps: uint8(r.steps)
        });
    }

    function sell(uint256 id, uint256 tokensIn, uint256 minQuoteOut, address beneficiary, address)
        external
        returns (SellOut memory, SellEv memory e)
    {
        S.LaunchV2 storage L = _launch(id);
        (W.BookSell memory r, TradeAfter memory b) = _sell(id, tokensIn, minQuoteOut);
        S.Layout storage s = S.layout();
        s.held[L.token] += (r.tokensIn - r.unfilled) * TOKEN_SCALE;
        s.held[L.quote] -= r.out;
        (e.traderRef, e.creatorRef) = _creditFees(id, L, b, r.fees, _who(beneficiary));
        (e.gross, e.fees, e.sqrtBefore, e.sqrtF) = (r.gross, r.fees, uint128(r.sqrtBefore), uint128(b.sqrtF));
        (e.floor, e.cushion, e.sCirc, e.bidMoney) = (b.floor, b.cushion, b.sCirc, b.bidMoney);
        return (_sellOut(r), e);
    }


    function simSell(uint256 id, uint256 tokensIn, address) external returns (SellOut memory) {
        _launch(id);
        if (tokensIn % TOKEN_SCALE != 0) revert IFloorAmm.BadArgument();
        bytes memory ret =
            _hop(address(sellEngine), abi.encodeCall(IFloorSellEngine.sell, (id, tokensIn / TOKEN_SCALE, 0, false)));
        (W.BookSell memory r,) = abi.decode(ret, (W.BookSell, TradeAfter));
        return _sellOut(r);
    }








    function teamShareBuy(uint256 id, address member, uint256 amount, uint256 minTokensOut) external returns (BuyOut memory) {
        S.LaunchV2 storage L = _launch(id);
        S.RewardsV2 storage R = S.layout().rewards[id];
        uint256 place = _placeOf(R, member);
        uint256 c = R.slotOwed[place];
        uint256 spend = amount == 0 || amount > c ? c : amount;
        if (spend == 0) revert IFloorAmm.NothingToDo();


        R.slotOwed[place] = uint128(c - spend);
        R.slotOwedTotal -= uint128(spend);
        (W.BookBuy memory r, TradeAfter memory b) = _buy(id, spend, minTokensOut);
        _payMs(id, L, r, b);
        R.slotOwed[place] += uint128(r.refund);
        R.slotOwedTotal += uint128(r.refund);
        (uint256 traderRef, uint256 creatorRef) = _creditFees(id, L, b, r.fees, _who(member));
        uint64 bought = R.slotBoughtOwed[place] + uint64(r.tokens);
        R.slotBoughtOwed[place] = bought;
        R.slotBoughtTotal += uint64(r.tokens);
        _emitBuy(id, L, b, r, member, member, traderRef, creatorRef, KIND_TEAM_SHARE);
        _emitShareBought(id, R, member, place, r, bought);
        return _buyOut(r);
    }

    function _placeOf(S.RewardsV2 storage R, address member) internal view returns (uint256) {
        if (member != address(0)) {
            for (uint256 i; i < Rw.MAX_MEMBERS; ++i) {
                if (Sl.member(R, i) == member) return i;
            }
        }
        revert IFloorAmm.NotTeamMember();
    }

    function _emitShareBought(uint256 id, S.RewardsV2 storage R, address member, uint256 place, W.BookBuy memory r, uint64 bought)
        internal
    {
        uint64 day = uint64(block.timestamp / 86_400 + 1);
        bool first = R.teamShareBuyDay != day;
        R.teamShareBuyDay = day;
        emit IFloorAmm.TeamShareBought(
            id,
            member,
            uint8(place),
            r.gross - r.refund,
            r.refund,
            r.tokens * TOKEN_SCALE,
            R.slotOwed[place],
            uint256(bought) * TOKEN_SCALE,
            day,
            first
        );
    }



    function creditBacking(uint256 id, uint256 amount) external payable {
        S.LaunchV2 storage L = _launch(id);
        W.Book memory bk = St.load(L);
        (bool ok, uint256 sc) = Sup.circulating(L.supply, 0, W.forSale(bk), W.boughtBack(bk), L.deadTokens);
        if (!ok || sc == 0) revert IFloorAmm.NothingToDo();
        uint128 fAfter = Cr.add(L.f, amount);
        L.f = fAfter;
        S.layout().held[L.quote] += amount;
        emit BackingCredited(id, msg.sender, amount, fAfter, uint64(block.number));
    }


    function heldIn(address x) external view returns (uint256) {
        return Cr.heldIn(x);
    }














    function _creditFees(uint256 id, S.LaunchV2 storage L, TradeAfter memory b, uint256[5] memory fees, address trader)
        internal
        virtual
        returns (uint256 toRefs, uint256 toCreatorRefs)
    {
        S.RewardsV2 storage R = S.layout().rewards[id];
        uint256 f0 = L.f;
        toCreatorRefs = Cr.team(L, R, fees[1]);
        uint256 dust = L.f - f0;
        toRefs = _creditPlatform(L.quote, R, fees[2], trader);
        if (fees[3] != 0) R.cutOwed = Cr.add(R.cutOwed, fees[3]);
        Cr.holderFee(id, L, R, fees[4]);
        if (toRefs != 0) S.layout().held[L.quote] -= toRefs;
        f0 = L.f - f0;
        (b.floor, b.bidMoney) = (b.floor + f0, b.bidMoney + f0 - dust);
    }

    function _creditPlatform(address q, S.RewardsV2 storage R, uint256 fee, address trader) internal returns (uint256 toRefs) {
        if (fee == 0) return 0;
        Rw.Store storage rs = Rw.store();
        address[3] memory tr = rs.traderRefs[trader];
        uint256 rest = fee;

        if (tr[0] != address(0)) {
            uint256[3] memory rr;

            (uint256[3] memory bps, uint256 og) = Rw.traderBps(rs, tr);
            (rr, rest) = Rw.slices(fee, [true, tr[1] != address(0), tr[2] != address(0)], bps);
            for (uint256 i; i < 3; ++i) {
                if (rr[i] == 0) continue;
                Rw.Owed storage o = rs.owed[tr[i]][q];
                o.traderRef = Cr.add(o.traderRef, rr[i]);
                toRefs += rr[i];
            }
            rs.owedTotal[q] += toRefs;
            Cr.noteRefs(0, rr, og);
            if (toRefs != 0) Cr.noteRefWallet(trader);
        }
        R.platformOwed = Cr.add(R.platformOwed, rest);
    }



    function _countRefVolume(uint256 id, address trader, uint256 gross, uint256 refund) internal {
        address r1 = Rw.store().traderRefs[trader][0];
        if (r1 == address(0)) return;
        mapping(address => uint256) storage rv = S.layout().refVolume[id];
        rv[r1] = D3.refVolumeAdd(rv[r1], D3.buyVolume(gross, refund));
    }



    function _who(address to) internal view returns (address) {
        return to == address(this) || Rw.store().traderRefs[to][0] != address(0) ? to : tx.origin;
    }




    function _emitBuy(
        uint256 id,
        S.LaunchV2 storage L,
        TradeAfter memory b,
        W.BookBuy memory r,
        address trader,
        address recipient,
        uint256 traderRef,
        uint256 creatorRef,
        uint8 kind
    ) internal {
        emit Trade(
            id,
            trader,
            recipient,
            true,
            r.gross,
            r.net,
            r.refund,
            r.tokens * TOKEN_SCALE,
            r.fees,
            traderRef,
            r.fromResale * TOKEN_SCALE,
            r.fromFirst * TOKEN_SCALE,
            0,
            uint128(r.sqrtBefore),
            uint128(r.sqrtAfter),
            uint128(b.sqrtF),
            b.floor,
            b.cushion,
            b.sCirc,
            uint8(r.steps),
            r.budgetHit,
            uint64(block.number),
            uint64(block.timestamp),
            kind,
            creatorRef,
            b.bidMoney,
            r.split.booked
        );
        Cr.emitRefs(id, trader);

        if (r.graduatedNow) {
            uint256 px = Q.priceX64(b.sqrtF) / TOKEN_SCALE;
            (,, uint256 bondTokens) = St.rec(L, 0);
            emit IFloorAmm.Graduated(id, px, Q.priceX64(b.sqrtP) / TOKEN_SCALE, r.bondingMoney, bondTokens * TOKEN_SCALE);
        }
    }
}
