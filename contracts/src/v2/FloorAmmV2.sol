// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {SafeERC20} from "@openzeppelin/contracts/token/ERC20/utils/SafeERC20.sol";
import {IERC20Permit} from "@openzeppelin/contracts/token/ERC20/extensions/IERC20Permit.sol";
import {UUPSUpgradeable} from "@openzeppelin/contracts-upgradeable/proxy/utils/UUPSUpgradeable.sol";
import {IFloorAmm} from "../interfaces/IFloorAmm.sol";
import {FloorStorage} from "../FloorStorage.sol";
import {FloorRewards} from "../libraries/FloorRewards.sol";
import {FloorBookStorage as S} from "./storage/FloorBookStorage.sol";
import {FloorCreditV2 as Cr, IFloorTokenV2} from "./engines/FloorCreditV2.sol";
import {FloorBookMath} from "./math/FloorBookMath.sol";
import {FloorDealFeeV2 as Df} from "./math/FloorDealFeeV2.sol";
import {FloorSlotV2 as Sl} from "./FloorSlotV2.sol";
import {IFloorBookEvents} from "./FloorBookTypes.sol";
import {IFloorBookEngine, KIND_TRADE} from "./engines/IFloorBookEngine.sol";
import {FloorQuoteAlias} from "./FloorQuoteAlias.sol";
import {IFloorAmmHolders} from "./token/IFloorAmmHolders.sol";


interface IFloorRouterDeployerV2 {
    function familyOf(address instance) external view returns (uint8);
}



interface IFloorAmmV2Sim {
    function simBuy(uint256 id, uint256 gross, address beneficiary) external view returns (IFloorBookEngine.BuyOut memory);
    function simSell(uint256 id, uint256 tokensIn, address beneficiary) external view returns (IFloorBookEngine.SellOut memory);
}





contract FloorAmmV2 is FloorStorage, UUPSUpgradeable, IFloorBookEvents {
    using SafeERC20 for IERC20;


    uint256 internal constant TOKEN_SCALE = 1e12;

    address internal constant DEAD_ONE = 0x0000000000000000000000000000000000000001;
    address internal constant DEAD_42069 = 0xdEAD000000000000000042069420694206942069;

    IFloorBookEngine public immutable bookEngine;

    address public immutable nextModule;



    IFloorRouterDeployerV2 public immutable routerDeployer;

    constructor(IFloorBookEngine book_, address next_, IFloorRouterDeployerV2 routers_) {
        bookEngine = book_;
        nextModule = next_;
        routerDeployer = routers_;
        _disableInitializers();
    }


    function _authorizeUpgrade(address) internal view override {
        Layout storage s = _s();
        address t = s.timelock;
        if (msg.sender != (t == address(0) ? s.authority : t)) revert IFloorAmm.NotTimelock();
    }

    fallback() external payable {
        address m = nextModule;
        assembly ("memory-safe") {
            calldatacopy(0, 0, calldatasize())
            let ok := delegatecall(gas(), m, 0, calldatasize(), 0, 0)
            returndatacopy(0, 0, returndatasize())
            switch ok
            case 0 { revert(0, returndatasize()) }
            default { return(0, returndatasize()) }
        }
    }




    function buy(uint256 launchId, uint256 amountIn, uint256 minTokensOut, address to, uint256 deadline)
        external
        payable
        nonReentrant
        returns (IFloorAmm.BuyResult memory)
    {
        _deadline(deadline);
        S.LaunchV2 storage L = _launchV2(launchId);
        address q = L.quote;
        if (q == NATIVE_QUOTE ? msg.value != amountIn : msg.value != 0) revert IFloorAmm.BadValue();
        uint256 got = q == NATIVE_QUOTE ? amountIn : _pullIn(q, msg.sender, amountIn);
        return _buyFlow(launchId, L, got, minTokensOut, to, msg.sender, msg.sender);
    }


    function buyFromBalance(uint256 launchId, uint256 minTokensOut, address to, address refundTo, uint256 deadline)
        external
        nonReentrant
        returns (IFloorAmm.BuyResult memory)
    {
        _deadline(deadline);
        S.LaunchV2 storage L = _launchV2(launchId);
        address q = L.quote;
        if (q == NATIVE_QUOTE) revert IFloorAmm.BadArgument();
        return _buyFlow(launchId, L, _fromBalanceV2(q), minTokensOut, to, refundTo, msg.sender);
    }


    function sell(uint256 launchId, uint256 tokensIn, uint256 minQuoteOut, address to, uint256 deadline)
        external
        nonReentrant
        returns (uint256)
    {
        _deadline(deadline);
        S.LaunchV2 storage L = _launchV2(launchId);
        _takeTokens(L.token, tokensIn);
        return _sellFlow(launchId, L, tokensIn, minQuoteOut, to, msg.sender, msg.sender, msg.sender);
    }


    function sellWithPermit(
        uint256 launchId,
        uint256 tokensIn,
        uint256 minQuoteOut,
        address to,
        uint256 deadline,
        uint256 permitDeadline,
        uint8 v,
        bytes32 r,
        bytes32 s
    ) external nonReentrant returns (uint256) {
        _deadline(deadline);
        S.LaunchV2 storage L = _launchV2(launchId);
        address t = L.token;
        try IERC20Permit(t).permit(msg.sender, address(this), tokensIn, permitDeadline, v, r, s) {} catch {}
        _takeTokens(t, tokensIn);
        return _sellFlow(launchId, L, tokensIn, minQuoteOut, to, msg.sender, msg.sender, msg.sender);
    }



    function sellFromBalance(uint256 launchId, uint256 minQuoteOut, address to, uint256 deadline)
        external
        nonReentrant
        returns (uint256)
    {
        _deadline(deadline);
        S.LaunchV2 storage L = _launchV2(launchId);
        uint256 free = _fromBalanceV2(L.token);
        uint256 rest = free % TOKEN_SCALE;
        if (free == rest) revert IFloorAmm.NothingToDo();
        uint256 out = _sellFlow(launchId, L, free - rest, minQuoteOut, to, to, address(0), msg.sender);
        if (rest != 0) IERC20(L.token).safeTransfer(to, rest);
        return out;
    }






    function buyFor(uint256 launchId, uint256 amountIn, uint256 minTokensOut, address to, uint256 deadline, address trader)
        external
        payable
        nonReentrant
        returns (IFloorAmm.BuyResult memory)
    {
        _routerFor(trader);
        _deadline(deadline);
        S.LaunchV2 storage L = _launchV2(launchId);
        address q = L.quote;
        if (q == NATIVE_QUOTE ? msg.value != amountIn : msg.value != 0) revert IFloorAmm.BadValue();
        uint256 got = q == NATIVE_QUOTE ? amountIn : _pullIn(q, msg.sender, amountIn);
        return _buyFlow(launchId, L, got, minTokensOut, to, msg.sender, trader);
    }


    function buyFromBalanceFor(
        uint256 launchId,
        uint256 minTokensOut,
        address to,
        address refundTo,
        uint256 deadline,
        address trader
    ) external nonReentrant returns (IFloorAmm.BuyResult memory) {
        _routerFor(trader);
        _deadline(deadline);
        S.LaunchV2 storage L = _launchV2(launchId);
        address q = L.quote;
        if (q == NATIVE_QUOTE) revert IFloorAmm.BadArgument();
        return _buyFlow(launchId, L, _fromBalanceV2(q), minTokensOut, to, refundTo, trader);
    }




    function sellFromBalanceFor(uint256 launchId, uint256 minQuoteOut, address to, uint256 deadline, address trader)
        external
        nonReentrant
        returns (uint256)
    {
        _routerFor(trader);
        _deadline(deadline);
        S.LaunchV2 storage L = _launchV2(launchId);
        uint256 free = _fromBalanceV2(L.token);
        uint256 rest = free % TOKEN_SCALE;
        if (free == rest) revert IFloorAmm.NothingToDo();
        uint256 out = _sellFlow(launchId, L, free - rest, minQuoteOut, to, to, address(0), trader);
        if (rest != 0) IERC20(L.token).safeTransfer(to, rest);
        return out;
    }




    function _routerFor(address trader) internal view {
        IFloorRouterDeployerV2 d = routerDeployer;
        if (address(d).code.length == 0 || d.familyOf(msg.sender) == 0) revert IFloorAmm.NotRouter();
        if (trader == address(0)) revert IFloorAmm.BadArgument();
    }





    function teamShareBuy(uint256 launchId, uint256 amount, uint256 minTokensOut, uint256 deadline)
        external
        nonReentrant
        returns (IFloorAmm.BuyResult memory)
    {
        _deadline(deadline);
        S.LaunchV2 storage L = _launchV2(launchId);
        S.RewardsV2 storage R = S.layout().rewards[launchId];
        (uint256 place, uint16 bps, uint16 abps) = _dealPlace(R, msg.sender);
        uint256 gross;
        uint256 held;
        if (bps != 0 || abps != 0) {
            uint256 c = R.slotOwed[place];
            gross = amount == 0 || amount > c ? c : amount;
            if (gross == 0) revert IFloorAmm.NothingToDo();

            (, uint256 f, uint256 rest) = Df.dealFee(gross, bps);
            (, uint256 a, uint256 m) = Df.dealFee(rest, abps);
            (held, amount) = (f + a, m);
            R.slotOwed[place] = uint128(c - held);
            R.slotOwedTotal -= uint128(held);
        }
        IFloorBookEngine.BuyOut memory r = abi.decode(
            _hop(address(bookEngine), abi.encodeCall(IFloorBookEngine.teamShareBuy, (launchId, msg.sender, amount, minTokensOut))),
            (IFloorBookEngine.BuyOut)
        );
        if (bps != 0 || abps != 0) _dealSettle(launchId, L.quote, R, place, bps, abps, gross, held, r.spent);
        return _result(r, L);
    }


    function _dealPlace(S.RewardsV2 storage R, address member) internal view returns (uint256, uint16, uint16) {
        for (uint256 i; i < 10; ++i) {
            if (Sl.member(R, i) == member) return (i, R.slotDealFeeBps[i], R.slotAgencyBps[i]);
        }
        return (0, 0, 0);
    }




    function _dealSettle(uint256 id, address q, S.RewardsV2 storage R, uint256 place, uint16 bps, uint16 abps, uint256 gross, uint256 held, uint256 spent)
        internal
    {
        (, uint256 x) = Df.dealFeeDebit(spent, abps);
        (, x) = Df.dealFeeDebit(x, bps);
        if (x > gross) x = gross;
        (, uint256 fee, uint256 rest) = Df.dealFee(x, bps);
        uint256 ap = rest - spent;
        uint256 back = held - fee - ap;
        if (back != 0) {
            R.slotOwed[place] += uint128(back);
            R.slotOwedTotal += uint128(back);
        }
        if (fee != 0) R.platformOwed = Cr.add(R.platformOwed, fee);
        emit IFloorAmm.DealFeePaid(id, uint8(place), msg.sender, x, fee);
        if (ap != 0) {
            address agency = R.slotAgency[place];
            S.layout().held[q] -= ap;
            _payQuote(q, agency, ap);
            emit IFloorAmm.TeamSlotAgencyPaid(id, uint8(place), msg.sender, agency, ap);
        }
    }


    function creditBacking(uint256 launchId, uint256 amount) external payable nonReentrant {
        S.LaunchV2 storage L = _launchV2(launchId);
        address q = L.quote;
        if (q == NATIVE_QUOTE ? msg.value != amount : msg.value != 0) revert IFloorAmm.BadValue();
        uint256 got = q == NATIVE_QUOTE ? amount : _pullIn(q, msg.sender, amount);
        if (got == 0) revert IFloorAmm.NothingToDo();
        _hop(address(bookEngine), abi.encodeCall(IFloorBookEngine.creditBacking, (launchId, got)));
    }



    function creditPlatform(uint256 launchId, uint256 amount, bytes32 memo) external payable nonReentrant {
        S.LaunchV2 storage L = _launchV2(launchId);
        address q = L.quote;
        if (q == NATIVE_QUOTE ? msg.value != amount : msg.value != 0) revert IFloorAmm.BadValue();
        uint256 got = q == NATIVE_QUOTE ? amount : _pullIn(q, msg.sender, amount);
        if (got == 0) revert IFloorAmm.NothingToDo();
        S.RewardsV2 storage R = S.layout().rewards[launchId];
        R.platformOwed = Cr.add(R.platformOwed, got);
        S.layout().held[q] += got;
        emit IFloorAmm.PlatformCredited(launchId, msg.sender, q, got, memo);
    }







    function noteMove(address from, address to, uint256 value, uint256 fromBalance, uint256 toBalance) external {
        uint256 id = S.layout().launchOfToken[msg.sender];
        if (id == 0) revert NotToken();
        emit HolderMoved(id, from, to, value, fromBalance, toBalance);
        if (to == address(0)) {
            _hop(nextModule, abi.encodeCall(IFloorAmmHolders.noteBurn, (value)));
        } else if ((to == DEAD_ONE || to == DEAD_42069) && from != to) {
            uint256 other = IERC20(msg.sender).balanceOf(to == DEAD_ONE ? DEAD_42069 : DEAD_ONE);
            _hop(nextModule, abi.encodeCall(IFloorAmmHolders.noteDead, (toBalance + other)));
        }
    }




    function quoteBuy(uint256 launchId, uint256 amountIn, address to) external view returns (IFloorAmm.BuyResult memory) {
        S.LaunchV2 storage L = _launchV2(launchId);
        return _result(IFloorAmmV2Sim(address(this)).simBuy(launchId, amountIn, to), L);
    }


    function quoteSell(uint256 launchId, uint256 tokensIn, address to) external view returns (uint256) {
        _launchV2(launchId);
        return IFloorAmmV2Sim(address(this)).simSell(launchId, tokensIn, to).quoteOut;
    }


    function simBuy(uint256 id, uint256 gross, address beneficiary) external returns (IFloorBookEngine.BuyOut memory) {
        return abi.decode(
            _hop(address(bookEngine), abi.encodeCall(IFloorBookEngine.simBuy, (id, gross, beneficiary))),
            (IFloorBookEngine.BuyOut)
        );
    }

    function simSell(uint256 id, uint256 tokensIn, address beneficiary) external returns (IFloorBookEngine.SellOut memory) {
        return abi.decode(
            _hop(address(bookEngine), abi.encodeCall(IFloorBookEngine.simSell, (id, tokensIn, beneficiary))),
            (IFloorBookEngine.SellOut)
        );
    }







    function relayBook(uint256 launchId) external nonReentrant {
        _launchV2(launchId);
        bytes memory r = _hop(address(bookEngine), abi.encodeCall(IFloorBookEngine.relayBook, (launchId)));
        if (!abi.decode(r, (bool))) emit BookRelayed(launchId, true);
    }





    function relayBooks(uint256 from, uint256 to) external nonReentrant {
        uint256 n = S.layout().launchCount;
        if (to > n) to = n;
        for (uint256 id = from == 0 ? 1 : from; id <= to; ++id) {
            (bool ok, bytes memory r) = address(bookEngine).delegatecall(abi.encodeCall(IFloorBookEngine.relayBook, (id)));
            if (!ok) emit BookRelayed(id, false);
            else if (!abi.decode(r, (bool))) emit BookRelayed(id, true);
        }
    }



    function roomOf() external view {
        address eng = address(bookEngine);
        assembly ("memory-safe") {
            let o := mload(0x40)
            calldatacopy(o, 0, calldatasize())
            let ok := staticcall(gas(), eng, o, calldatasize(), 0, 0)
            returndatacopy(o, 0, returndatasize())
            if iszero(ok) { revert(o, returndatasize()) }
            return(o, returndatasize())
        }
    }





    function _buyFlow(
        uint256 id,
        S.LaunchV2 storage L,
        uint256 got,
        uint256 minOut,
        address to,
        address refundTo,
        address trader
    ) internal
        returns (IFloorAmm.BuyResult memory)
    {

        if (to == address(this) || refundTo == address(this)) revert IFloorAmm.BadValue();

        if (refundTo == address(0)) revert IFloorAmm.BadArgument();
        Cr.deferHolder();
        IFloorBookEngine.BuyOut memory r = abi.decode(
            _hop(address(bookEngine), abi.encodeCall(IFloorBookEngine.buy, (id, got, minOut, to, trader, KIND_TRADE))), (IFloorBookEngine.BuyOut)
        );
        Cr.flushHolder(id, L.token);
        if (r.tokensOut != 0) IERC20(L.token).safeTransfer(to, r.tokensOut);
        _payQuote(L.quote, refundTo, r.refund);
        return _result(r, L);
    }





    function _sellFlow(
        uint256 id,
        S.LaunchV2 storage L,
        uint256 tokens,
        uint256 minOut,
        address to,
        address back,
        address seller,
        address trader
    ) internal returns (uint256) {
        if (tokens % TOKEN_SCALE != 0) revert IFloorAmm.BadArgument();

        if (to == address(this) || back == address(this)) revert IFloorAmm.BadValue();

        if (to == address(0) || back == address(0)) revert IFloorAmm.BadArgument();
        Cr.deferSellFee();
        (IFloorBookEngine.SellOut memory r, IFloorBookEngine.SellEv memory e) = abi.decode(
            _hop(address(bookEngine), abi.encodeCall(IFloorBookEngine.sell, (id, tokens, minOut, trader == msg.sender ? to : trader, trader))),
            (IFloorBookEngine.SellOut, IFloorBookEngine.SellEv)
        );
        if (r.unfilled != 0) IERC20(L.token).safeTransfer(back, r.unfilled);
        uint256 toF = Cr.flushSellFee(id, L, S.layout().rewards[id]);
        (e.floor, e.bidMoney) = (e.floor + toF, e.bidMoney + toF);
        _emitSell(id, trader, to, r, e);
        _payQuote(L.quote, to, r.quoteOut);
        if (seller != address(0)) _payEmptied(id, L, seller);
        return r.quoteOut;
    }


    function _emitSell(
        uint256 id,
        address trader,
        address to,
        IFloorBookEngine.SellOut memory r,
        IFloorBookEngine.SellEv memory e
    ) internal {
        uint256[4] memory noMs;
        emit Trade(
            id,
            trader,
            to,
            false,
            e.gross,
            r.quoteOut,
            0,
            r.tokensTaken,
            e.fees,
            e.traderRef,
            0,
            0,
            r.unfilled,
            e.sqrtBefore,
            r.sqrtAfter,
            e.sqrtF,
            e.floor,
            e.cushion,
            e.sCirc,
            r.steps,
            false,
            uint64(block.number),
            uint64(block.timestamp),
            0,
            e.creatorRef,
            e.bidMoney,
            noMs
        );
        Cr.emitRefs(id, trader);
    }



    function _payEmptied(uint256 id, S.LaunchV2 storage L, address seller) internal {
        address t = L.token;
        if (IERC20(t).balanceOf(seller) != 0) return;
        S.RewardsV2 storage R = S.layout().rewards[id];
        (,, uint128 owed,,) = IFloorTokenV2(t).positionOf(seller);
        if (owed == 0 || owed > R.holderOwed) return;
        uint256 h = IFloorTokenV2(t).takeOwed(seller);
        R.holderOwed -= uint128(h);
        S.layout().held[L.quote] -= h;
        _payQuote(L.quote, seller, h);
    }


    function _result(IFloorBookEngine.BuyOut memory r, S.LaunchV2 storage) internal pure returns (IFloorAmm.BuyResult memory) {
        return IFloorAmm.BuyResult({
            tokensOut: r.tokensOut,
            spent: r.spent,
            refund: r.refund,
            priceAfterX64: FloorBookMath.priceX64(r.sqrtAfter) / TOKEN_SCALE,
            graduatedNow: r.graduatedNow,
            endedNow: false,
            budgetHit: r.budgetHit
        });
    }

    function _launchV2(uint256 id) internal view returns (S.LaunchV2 storage L) {
        L = S.layout().launches[id];
        if (L.token == address(0)) revert IFloorAmm.UnknownLaunch();
    }




    function _fromBalanceV2(address x) internal returns (uint256) {
        if (FloorQuoteAlias.refused(x)) revert IFloorAmm.BadArgument();
        uint256 held = abi.decode(_hop(address(bookEngine), abi.encodeCall(IFloorBookEngine.heldIn, (x))), (uint256));
        uint256 bal = IERC20(x).balanceOf(address(this));
        if (bal <= held) revert IFloorAmm.NothingToDo();
        return bal - held;
    }


    function _takeTokens(address t, uint256 tokensIn) internal {
        if (tokensIn % TOKEN_SCALE != 0) revert IFloorAmm.BadArgument();
        IERC20(t).safeTransferFrom(msg.sender, address(this), tokensIn);
    }

    function _pullIn(address q, address from, uint256 amount) internal returns (uint256 got) {
        if (amount == 0) return 0;
        uint256 b0 = IERC20(q).balanceOf(address(this));
        IERC20(q).safeTransferFrom(from, address(this), amount);
        uint256 b1 = IERC20(q).balanceOf(address(this));
        got = b1 > b0 ? b1 - b0 : 0;
        if (got == 0) revert IFloorAmm.QuoteTransferShort();
        if (got < amount) ++_s().risk[q].shortIns;
    }


    function _payQuote(address q, address to, uint256 amount) internal {
        if (amount == 0 || FloorRewards.tryTransfer(q, to, amount)) return;
        FloorRewards.owePayout(to, q, amount);
        QuoteRisk storage k = _s().risk[q];
        ++k.failedOuts;
        k.lastFailBlock = uint64(block.number);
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
}
