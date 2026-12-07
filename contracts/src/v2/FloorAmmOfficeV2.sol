// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {SafeERC20} from "@openzeppelin/contracts/token/ERC20/utils/SafeERC20.sol";
import {IFloorAmm} from "../interfaces/IFloorAmm.sol";
import {FloorStorage} from "../FloorStorage.sol";
import {FloorRewards as Rw} from "../libraries/FloorRewards.sol";
import {IFloorBookEvents} from "./FloorBookTypes.sol";
import {FloorBookStorage as S} from "./storage/FloorBookStorage.sol";
import {FloorCreditV2 as Cr} from "./engines/FloorCreditV2.sol";
import {IFloorBookEngine, KIND_TRADE} from "./engines/IFloorBookEngine.sol";
import {FloorAmmOfficeStorage as Os} from "./FloorAmmOfficeStorage.sol";
import {FloorOfficeV2 as M} from "./math/FloorOfficeV2.sol";


interface IFloorAmmOfficeSelf {
    function bookEngine() external view returns (address);
    function simSell(uint256 id, uint256 tokensIn, address beneficiary) external view returns (IFloorBookEngine.SellOut memory);
}










contract FloorAmmOfficeV2 is FloorStorage, IFloorBookEvents {
    using SafeERC20 for IERC20;


    uint256 internal constant TOKEN_SCALE = 1e12;


    address public immutable nextModule;

    constructor(address next_) {
        nextModule = next_;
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



    function officeOpen(bytes32 officeId, address quote) external nonReentrant {
        Os.Layout storage l = Os.layout();
        if (officeId == bytes32(0) || l.used[officeId]) revert IFloorAmm.OfficeExists();
        if (!_s().quotes[quote].listed) revert IFloorAmm.QuoteNotListed();
        l.used[officeId] = true;
        Os.Office storage O = l.offices[officeId];
        (O.controller, O.opened, O.mergeable, O.cap, O.quote) = (msg.sender, true, true, uint16(M.MEMBERS_MAX), quote);
        O.members.push(Os.Member({wallet: msg.sender, shareBps: 0, units: 0}));
        O.slot[msg.sender] = 1;
        emit IFloorAmm.OfficeOpened(officeId, msg.sender, quote);
    }

    function officeAddMember(bytes32 officeId, address member) external nonReentrant {
        Os.Office storage O = _controlled(officeId);
        if (member == address(0)) revert IFloorAmm.BadArgument();
        if (O.slot[member] != 0) revert IFloorAmm.OfficeAlreadyMember();
        _err(M.checkAddMember(O.members.length, O.cap));
        O.members.push(Os.Member({wallet: member, shareBps: 0, units: 0}));
        O.slot[member] = O.members.length;
        emit IFloorAmm.OfficeMemberAdded(officeId, member);
    }


    function officeRemoveMember(bytes32 officeId, address member) external nonReentrant {
        Os.Office storage O = _controlled(officeId);
        if (member == O.controller) revert IFloorAmm.OfficeControllerLeaves();
        _leave(officeId, O, _slotOf(O, member), true);
    }



    function officeLeave(bytes32 officeId) external nonReentrant {
        Os.Office storage O = _office(officeId);
        uint256 i = _slotOf(O, msg.sender);
        if (msg.sender == O.controller && O.members.length > 1) revert IFloorAmm.OfficeControllerLeaves();
        _leave(officeId, O, i, false);
    }

    function officeSetShare(bytes32 officeId, address member, uint16 shareBps) external nonReentrant {
        Os.Office storage O = _controlled(officeId);
        Os.Member storage m = O.members[_slotOf(O, member)];
        (uint8 err, uint256 sum) = M.checkSetShare(O.shareSum, m.shareBps, shareBps);
        _err(err);
        (m.shareBps, O.shareSum) = (shareBps, uint16(sum));
        emit IFloorAmm.OfficeShareSet(officeId, member, shareBps, uint16(sum));
    }

    function officeProposeController(bytes32 officeId, address member) external nonReentrant {
        Os.Office storage O = _controlled(officeId);
        if (member != address(0)) _slotOf(O, member);
        O.pendingController = member;
        emit IFloorAmm.OfficeControllerProposed(officeId, member);
    }

    function officeAcceptController(bytes32 officeId) external nonReentrant {
        Os.Office storage O = _office(officeId);
        _slotOf(O, msg.sender);
        if (O.pendingController != msg.sender) revert IFloorAmm.OfficeNotController();
        (O.controller, O.pendingController) = (msg.sender, address(0));

        (O.mergeWith, O.mergeController, O.mergeInto) = (bytes32(0), address(0), false);
        emit IFloorAmm.OfficeControllerSet(officeId, msg.sender);
    }





    function officeDeposit(bytes32 officeId, uint256 amount) external payable nonReentrant {
        Os.Office storage O = _office(officeId);
        _slotOf(O, msg.sender);
        uint256 v = _value(O);
        address q = O.quote;
        uint256 got = _pull(q, amount);
        (uint8 err, uint256 units) = M.mintUnits(got, O.unitsTotal, v);
        _err(err);
        uint256 u = uint256(O.unitsTotal) + units;
        uint256 c = uint256(O.cash) + got;
        if (u > type(uint128).max || c > type(uint128).max) revert IFloorAmm.OfficeOverflow();
        Os.Member storage m = O.members[O.slot[msg.sender] - 1];
        m.units += uint128(units);
        (O.unitsTotal, O.cash) = (uint128(u), uint128(c));
        S.layout().held[q] += got;
        emit IFloorAmm.OfficeDeposit(officeId, msg.sender, got, units, v, u);
    }



    function officeBuy(bytes32 officeId, uint256 launchId, uint256 gross, uint256 minTokens) external nonReentrant {
        Os.Office storage O = _office(officeId);
        Os.Member storage m = O.members[_slotOf(O, msg.sender)];
        S.LaunchV2 storage L = _launch(launchId);
        if (L.quote != O.quote) revert IFloorAmm.OfficeWrongQuote();
        (uint256 p, bool fresh) = _check(O, m.shareBps, launchId, gross);
        S.Layout storage s = S.layout();
        s.held[L.quote] -= gross;
        Cr.deferHolder();
        IFloorBookEngine.BuyOut memory r = abi.decode(
            _hop(_engine(), abi.encodeCall(IFloorBookEngine.buy, (launchId, gross, minTokens, address(this), address(this), KIND_TRADE))),
            (IFloorBookEngine.BuyOut)
        );
        Cr.flushHolder(launchId, L.token);
        s.held[L.quote] += r.refund;
        uint256 spent = gross - r.refund;
        O.cash -= uint128(spent);
        Os.Position storage P = O.positions[p];
        if (fresh) {
            (P.launchId, P.buyer) = (launchId, msg.sender);
            ++O.nPositions;
        }
        uint256 cost = uint256(P.cost) + spent;
        if (cost > type(uint128).max) revert IFloorAmm.OfficeOverflow();
        (P.cost, P.tokens) = (uint128(cost), P.tokens + r.tokensOut);
        emit IFloorAmm.OfficeBuy(officeId, msg.sender, launchId, gross, r.tokensOut, r.refund);
    }


    function _check(Os.Office storage O, uint16 share, uint256 launchId, uint256 gross) internal view returns (uint256 p, bool fresh) {
        uint256 n = O.nPositions;
        uint256 open;
        p = n;
        for (uint256 i; i < n; ++i) {
            Os.Position storage P = O.positions[i];
            if (P.buyer != msg.sender) continue;
            open += P.cost;
            if (P.launchId == launchId) p = i;
        }
        _err(M.checkBuy(share, open, gross, O.cash, _value(O)));
        fresh = p == n;
        _err(M.checkPositions(n, fresh));
    }



    function officeSell(bytes32 officeId, uint256 launchId, address buyer, uint256 tokens, uint256 minOut) external nonReentrant {
        Os.Office storage O = _office(officeId);
        if (msg.sender != O.controller && (msg.sender != buyer || O.slot[msg.sender] == 0)) revert IFloorAmm.OfficeNotSeller();
        uint256 p = _position(O, launchId, buyer);
        Os.Position storage P = O.positions[p];
        if (tokens == 0) revert IFloorAmm.OfficeZeroAmount();
        if (tokens > P.tokens) revert IFloorAmm.OfficeNotHeld();
        S.LaunchV2 storage L = _launch(launchId);
        S.Layout storage s = S.layout();
        s.held[L.token] -= tokens;
        Cr.deferSellFee();
        (IFloorBookEngine.SellOut memory r, IFloorBookEngine.SellEv memory e) = abi.decode(
            _hop(_engine(), abi.encodeCall(IFloorBookEngine.sell, (launchId, tokens, minOut, address(this), address(this)))),
            (IFloorBookEngine.SellOut, IFloorBookEngine.SellEv)
        );
        s.held[L.token] += r.unfilled;
        uint256 toF = Cr.flushSellFee(launchId, L, s.rewards[launchId]);
        (e.floor, e.bidMoney) = (e.floor + toF, e.bidMoney + toF);
        _emitSell(launchId, r, e);
        s.held[L.quote] += r.quoteOut;
        uint256 c = uint256(O.cash) + r.quoteOut;
        if (c > type(uint128).max) revert IFloorAmm.OfficeOverflow();
        O.cash = uint128(c);
        _shed(O, p, r.tokensTaken);
        emit IFloorAmm.OfficeSell(officeId, msg.sender, buyer, launchId, r.tokensTaken, r.quoteOut, r.unfilled);
    }





    function officeProposeMerge(bytes32 officeId, bytes32 other, address newController) external nonReentrant {
        _propose(officeId, other, newController, false);
    }



    function officeProposeMergeInto(bytes32 officeId, bytes32 other, address newController) external nonReentrant {
        _propose(officeId, other, newController, true);
    }

    function _propose(bytes32 officeId, bytes32 other, address newController, bool into) internal {
        Os.Office storage O = _controlled(officeId);
        if (other == officeId || other == bytes32(0) || newController == address(0)) revert IFloorAmm.OfficeMergeMismatch();
        (O.mergeWith, O.mergeController, O.mergeInto) = (other, newController, into);
        emit IFloorAmm.OfficeMergeProposed(officeId, other, newController);
    }

    function officeCancelMerge(bytes32 officeId) external nonReentrant {
        Os.Office storage O = _controlled(officeId);
        (O.mergeWith, O.mergeController, O.mergeInto) = (bytes32(0), address(0), false);
        emit IFloorAmm.OfficeMergeCancelled(officeId);
    }






    function officeMergeAbsentB(bytes32 officeId, bytes32 other) external nonReentrant {
        Os.Layout storage l = Os.layout();
        Os.Office storage A = _controlled(officeId);
        address nc = _proposal(A, other, false);
        if (l.used[other]) revert IFloorAmm.OfficeExists();
        uint256 cap = A.cap;
        (uint8 e,) = M.checkMerge(A.members.length, cap, cap, cap, A.nPositions, 0);
        _err(e);
        l.used[other] = true;
        Os.Office storage B = l.offices[other];
        (B.opened, B.quote, B.cap, B.merging, B.mergeRole) = (true, A.quote, uint16(cap), officeId, 2);
        (A.merging, A.mergeRole, A.mergeLeft, A.mergeUnitsTo) = (other, 3, uint16(cap), A.unitsTotal);
        emit IFloorAmm.OfficeMergeStarted(officeId, other, nc, 0, 0, 0, uint16(cap));
    }





    function officeMergeAbsentA(bytes32 officeId, bytes32 other) external nonReentrant {
        Os.Layout storage l = Os.layout();
        Os.Office storage B = _controlled(officeId);
        address nc = _proposal(B, other, true);
        if (l.used[other]) revert IFloorAmm.OfficeExists();
        uint256 cap = B.cap;
        (uint8 e,) = M.checkMerge(cap, cap, B.members.length, cap, 0, B.nPositions);
        _err(e);
        l.used[other] = true;
        Os.Office storage A = l.offices[other];
        (A.controller, A.opened, A.mergeable, A.cap, A.quote) = (nc, true, true, uint16(cap), B.quote);
        (A.mergeWith, A.mergeController) = (officeId, nc);
        A.members.push(Os.Member({wallet: nc, shareBps: 0, units: 0}));
        A.slot[nc] = 1;
        emit IFloorAmm.OfficeOpened(other, nc, B.quote);
        uint256 uB = B.unitsTotal;
        _mergePositions(A, B);
        (A.cash, B.cash) = (B.cash, 0);
        A.mergeUnitsFrom = uint128(uB);
        (A.merging, A.mergeRole, B.merging, B.mergeRole, B.pendingController) = (officeId, 4, other, 2, address(0));
        emit IFloorAmm.OfficeMergeStarted(other, officeId, nc, uB, 0, 0, uint16(B.members.length));
    }


    function _proposal(Os.Office storage O, bytes32 other, bool into) internal view returns (address nc) {

        if (other == bytes32(0) || O.mergeWith != other || O.mergeInto != into) revert IFloorAmm.OfficeMergeMismatch();
        nc = O.mergeController;
    }




    function officeAcceptMerge(bytes32 officeId, bytes32 other, address newController) external nonReentrant {
        Os.Office storage B = _controlled(officeId);
        Os.Office storage A = Os.layout().offices[other];
        if (A.merging != bytes32(0)) revert IFloorAmm.OfficeMergeLocked();
        if (!A.opened || A.mergeWith != officeId || A.mergeController != newController || A.mergeInto) {
            revert IFloorAmm.OfficeMergeMismatch();
        }
        (uint8 e,) = M.checkMerge(A.members.length, A.cap, B.members.length, B.cap, A.nPositions, B.nPositions);
        _err(e);
        if (A.quote != B.quote) revert IFloorAmm.OfficeWrongQuote();
        if (A.slot[newController] == 0 && B.slot[newController] == 0) revert IFloorAmm.OfficeNotMember();
        uint256 vA = _value(A);
        uint256 vB = _value(B);
        uint256 uB = B.unitsTotal;
        _err(M.checkMergeValue(uB, vB, A.unitsTotal, vA));
        _mergePositions(A, B);
        uint256 c = uint256(A.cash) + B.cash;
        if (c > type(uint128).max) revert IFloorAmm.OfficeOverflow();
        (A.cash, B.cash) = (uint128(c), 0);
        (A.mergeUnitsFrom, A.mergeValueFrom, A.mergeUnitsTo, A.mergeValueTo) = (uint128(uB), uint128(vB), A.unitsTotal, uint128(vA));
        (A.merging, A.mergeRole, B.merging, B.mergeRole, B.pendingController) = (officeId, 1, other, 2, address(0));
        emit IFloorAmm.OfficeMergeStarted(other, officeId, newController, uB, vB, vA, uint16(B.members.length));
    }




    function officeMergeStep(bytes32 officeId) external nonReentrant {
        Os.Layout storage l = Os.layout();
        Os.Office storage A = l.offices[officeId];
        uint8 role = A.mergeRole;
        if (role != 1 && role != 3 && role != 4) revert IFloorAmm.OfficeNoMerge();
        bytes32 bId = A.merging;
        Os.Office storage B = l.offices[bId];
        uint256 left = role == 3 ? A.mergeLeft : B.members.length;
        (uint8 e, uint256 moved, uint256 shareFrom, uint256 leftAfter, bool last) = M.mergeStep(B.cap, left);
        _err(e);
        if (role != 4) {
            for (uint256 i = shareFrom; i < shareFrom + moved; ++i) {
                Os.Member storage a = A.members[i];
                if (a.shareBps != 0) a.shareBps = 0;
            }
        }
        uint256 sum;
        if (role == 3) A.mergeLeft = uint16(leftAfter);
        else sum = _movePage(A, B, left, leftAfter);
        uint256 total = uint256(A.mergeUnitsMoved) + sum;
        if (total > type(uint128).max) revert IFloorAmm.OfficeOverflow();
        emit IFloorAmm.OfficeMergeStep(officeId, bId, uint16(moved), uint16(leftAfter), sum);
        if (!last) {
            A.mergeUnitsMoved = uint128(total);
            return;
        }
        if (role == 3) {
            address nc = A.mergeController;
            if (A.slot[nc] == 0) {
                A.members.push(Os.Member({wallet: nc, shareBps: 0, units: 0}));
                A.slot[nc] = A.members.length;
                emit IFloorAmm.OfficeMemberAdded(officeId, nc);
            }
        }
        _finish(officeId, bId, A, B, total);
    }


    function _movePage(Os.Office storage A, Os.Office storage B, uint256 left, uint256 leftAfter) internal returns (uint256 sum) {
        (uint256 uF, uint256 vF, uint256 uT, uint256 vT) = (A.mergeUnitsFrom, A.mergeValueFrom, A.mergeUnitsTo, A.mergeValueTo);
        for (uint256 i = left; i > leftAfter;) {
            --i;
            Os.Member storage b = B.members[i];
            (address w, uint256 u) = (b.wallet, b.units);
            (uint8 err, uint256 mu) = M.mergeUnits(u, uF, vF, uT, vT);
            _err(err);
            sum += mu;
            uint256 k = A.slot[w];
            if (k == 0) {
                A.members.push(Os.Member({wallet: w, shareBps: 0, units: uint128(mu)}));
                A.slot[w] = A.members.length;
            } else if (mu != 0) {
                Os.Member storage a = A.members[k - 1];
                uint256 x = uint256(a.units) + mu;
                if (x > type(uint128).max) revert IFloorAmm.OfficeOverflow();
                a.units = uint128(x);
            }
            delete B.slot[w];
            B.members.pop();
        }
    }



    function _finish(bytes32 aId, bytes32 bId, Os.Office storage A, Os.Office storage B, uint256 total) internal {
        uint256 u = uint256(A.unitsTotal) + total;
        if (u > type(uint128).max) revert IFloorAmm.OfficeOverflow();
        address nc = A.mergeController;
        emit IFloorAmm.OfficeMerged(aId, bId, nc, A.mergeUnitsFrom, total, A.mergeValueFrom, A.mergeValueTo);
        (A.unitsTotal, A.shareSum, A.cap, A.mergeable, A.merged, A.mergedFrom) = (uint128(u), 0, A.cap + B.cap, true, true, bId);
        (A.controller, A.pendingController, A.mergeWith, A.mergeController, A.mergeInto) =
            (nc, address(0), bytes32(0), address(0), false);
        (A.mergeLeft, A.merging, A.mergeRole, A.mergeUnitsFrom, A.mergeValueFrom, A.mergeUnitsTo, A.mergeValueTo, A.mergeUnitsMoved) =
            (0, bytes32(0), 0, 0, 0, 0, 0, 0);
        _close(B, aId);
    }


    function _mergePositions(Os.Office storage A, Os.Office storage B) internal {
        uint256 nB = B.nPositions;
        for (uint256 j; j < nB; ++j) {
            Os.Position storage b = B.positions[j];
            uint256 nA = A.nPositions;
            uint256 k = nA;
            for (uint256 i; i < nA; ++i) {
                if (A.positions[i].launchId == b.launchId && A.positions[i].buyer == b.buyer) k = i;
            }
            Os.Position storage a = A.positions[k];
            if (k == nA) {
                (a.launchId, a.buyer) = (b.launchId, b.buyer);
                ++A.nPositions;
            }
            uint256 cost = uint256(a.cost) + b.cost;
            if (cost > type(uint128).max) revert IFloorAmm.OfficeOverflow();
            (a.cost, a.tokens) = (uint128(cost), a.tokens + b.tokens);
            delete B.positions[j];
        }
        B.nPositions = 0;
    }



    function _close(Os.Office storage B, bytes32 aId) internal {
        (B.controller, B.opened, B.mergeable, B.merged, B.cap, B.shareSum) = (address(0), false, false, false, 0, 0);
        (B.pendingController, B.quote, B.unitsTotal) = (address(0), address(0), 0);
        (B.mergeWith, B.mergeController, B.mergedFrom, B.merging, B.mergeRole) = (bytes32(0), address(0), aId, bytes32(0), 0);
        (B.mergeInto, B.mergeLeft) = (false, 0);
    }



    function officeOf(bytes32 officeId) external view returns (IFloorAmm.OfficeView memory r) {
        Os.Office storage O = Os.layout().offices[officeId];
        (r.opened, r.controller, r.pendingController, r.quote, r.cash, r.unitsTotal) =
            (O.opened, O.controller, O.pendingController, O.quote, O.cash, O.unitsTotal);
        (r.shareSum, r.cap, r.mergeable, r.merged) = (O.shareSum, O.cap, O.mergeable, O.merged);
        (r.mergeWith, r.mergeController, r.mergedFrom, r.merging) = (O.mergeWith, O.mergeController, O.mergedFrom, O.merging);
        uint256 n = O.members.length;
        r.members = new address[](n);
        for (uint256 i; i < n; ++i) r.members[i] = O.members[i].wallet;
        n = O.nPositions;
        r.positions = new IFloorAmm.OfficePositionView[](n);
        for (uint256 i; i < n; ++i) {
            Os.Position storage P = O.positions[i];
            r.positions[i] = IFloorAmm.OfficePositionView({launchId: P.launchId, buyer: P.buyer, tokens: P.tokens, cost: P.cost});
        }
    }

    function officeMemberOf(bytes32 officeId, address member) external view returns (uint256 units, uint16 shareBps) {
        Os.Office storage O = Os.layout().offices[officeId];
        uint256 k = O.slot[member];
        if (k == 0) return (0, 0);
        Os.Member storage m = O.members[k - 1];
        return (m.units, m.shareBps);
    }


    function officeValue(bytes32 officeId) external view returns (uint256) {
        Os.Office storage O = Os.layout().offices[officeId];
        return O.opened ? _value(O) : 0;
    }




    function _leave(bytes32 officeId, Os.Office storage O, uint256 i, bool byController) internal {
        Os.Member memory mem = O.members[i];
        uint256 n = O.nPositions;
        uint256[] memory launches = new uint256[](n);
        uint256[] memory outs = new uint256[](n);
        uint256 cashOut;
        if (mem.units != 0) {
            uint256[] memory tokens = new uint256[](n);
            for (uint256 k; k < n; ++k) (launches[k], tokens[k]) = (O.positions[k].launchId, O.positions[k].tokens / TOKEN_SCALE);
            uint8 err;
            (err, cashOut, outs) = M.leaveSlices(O.cash, tokens, mem.units, O.unitsTotal);
            _err(err);
            for (uint256 k; k < n; ++k) outs[k] *= TOKEN_SCALE;
            O.unitsTotal -= mem.units;
            O.cash -= uint128(cashOut);

            for (uint256 k = n; k > 0; --k) _shed(O, k - 1, outs[k - 1]);
        }
        _drop(O, i, mem);
        _payOut(officeId, O.quote, mem.wallet, cashOut);
        uint256 m;
        for (uint256 k; k < n; ++k) {
            if (outs[k] == 0) continue;
            address t = S.layout().launches[launches[k]].token;
            S.layout().held[t] -= outs[k];
            IERC20(t).safeTransfer(mem.wallet, outs[k]);
            (launches[m], outs[m]) = (launches[k], outs[k]);
            ++m;
        }
        assembly ("memory-safe") {
            mstore(launches, m)
            mstore(outs, m)
        }
        emit IFloorAmm.OfficeMemberLeft(officeId, mem.wallet, byController, mem.units, cashOut, launches, outs);
    }


    function _drop(Os.Office storage O, uint256 i, Os.Member memory mem) internal {
        O.shareSum -= mem.shareBps;
        uint256 last = O.members.length - 1;
        if (i != last) {
            Os.Member storage moved = O.members[last];
            O.members[i] = moved;
            O.slot[moved.wallet] = i + 1;
        }
        O.members.pop();
        delete O.slot[mem.wallet];
        if (O.pendingController == mem.wallet) O.pendingController = address(0);
        if (last == 0) {
            (O.controller, O.mergeWith, O.mergeController, O.mergeInto) = (address(0), bytes32(0), address(0), false);
        }
    }



    function _shed(Os.Office storage O, uint256 p, uint256 part) internal {
        Os.Position storage P = O.positions[p];
        (uint8 err, uint256 rel) = M.costRelease(P.cost, P.tokens, part);
        _err(err);
        (P.tokens, P.cost) = (P.tokens - part, P.cost - uint128(rel));
        if (P.tokens != 0) return;
        uint256 last = O.nPositions - 1;
        if (p != last) {
            Os.Position storage L = O.positions[last];
            (P.launchId, P.buyer, P.cost, P.tokens) = (L.launchId, L.buyer, L.cost, L.tokens);
        }
        delete O.positions[last];
        O.nPositions = uint8(last);
    }


    function _payOut(bytes32 officeId, address q, address to, uint256 amount) internal {
        if (amount == 0) return;
        S.layout().held[q] -= amount;
        if (Rw.tryTransfer(q, to, amount)) return;
        Rw.owePayout(to, q, amount);
        QuoteRisk storage k = _s().risk[q];
        ++k.failedOuts;
        k.lastFailBlock = uint64(block.number);
        emit IFloorAmm.OfficePayoutOwed(officeId, to, amount);
    }



    function _value(Os.Office storage O) internal view returns (uint256 v) {
        uint256 n = O.nPositions;
        uint256[] memory values = new uint256[](n);
        for (uint256 i; i < n; ++i) {
            Os.Position storage P = O.positions[i];
            values[i] = _positionValue(P.launchId, P.tokens);
        }
        uint8 err;
        (err, v) = M.poolValue(O.cash, values);
        _err(err);
    }

    function _positionValue(uint256 launchId, uint256 tokens) internal view returns (uint256) {
        uint256 whole = tokens - tokens % TOKEN_SCALE;
        if (whole == 0) return 0;
        try IFloorAmmOfficeSelf(address(this)).simSell(launchId, whole, address(this)) returns (IFloorBookEngine.SellOut memory r) {
            return r.quoteOut;
        } catch {
            return 0;
        }
    }


    function _pull(address q, uint256 amount) internal returns (uint256 got) {
        if (q == NATIVE_QUOTE) {
            if (msg.value != amount) revert IFloorAmm.BadValue();
            return amount;
        }
        if (msg.value != 0) revert IFloorAmm.BadValue();
        if (amount == 0) revert IFloorAmm.OfficeZeroAmount();
        uint256 b0 = IERC20(q).balanceOf(address(this));
        IERC20(q).safeTransferFrom(msg.sender, address(this), amount);
        uint256 b1 = IERC20(q).balanceOf(address(this));
        got = b1 > b0 ? b1 - b0 : 0;
        if (got == 0) revert IFloorAmm.QuoteTransferShort();
        if (got < amount) ++_s().risk[q].shortIns;
    }

    function _office(bytes32 officeId) internal view returns (Os.Office storage O) {
        O = Os.layout().offices[officeId];
        if (!O.opened) revert IFloorAmm.OfficeNotMember();
        if (O.merging != bytes32(0)) revert IFloorAmm.OfficeMergeLocked();
    }

    function _controlled(bytes32 officeId) internal view returns (Os.Office storage O) {
        O = _office(officeId);
        if (msg.sender != O.controller) revert IFloorAmm.OfficeNotController();
    }

    function _slotOf(Os.Office storage O, address w) internal view returns (uint256) {
        uint256 k = O.slot[w];
        if (k == 0) revert IFloorAmm.OfficeNotMember();
        return k - 1;
    }

    function _position(Os.Office storage O, uint256 launchId, address buyer) internal view returns (uint256) {
        uint256 n = O.nPositions;
        for (uint256 i; i < n; ++i) {
            if (O.positions[i].launchId == launchId && O.positions[i].buyer == buyer) return i;
        }
        revert IFloorAmm.OfficeNotHeld();
    }


    function _launch(uint256 id) internal view returns (S.LaunchV2 storage L) {
        L = S.layout().launches[id];
        if (L.token == address(0)) revert IFloorAmm.UnknownLaunch();
    }

    function _engine() internal view returns (address) {
        return IFloorAmmOfficeSelf(address(this)).bookEngine();
    }




    function _emitSell(uint256 id, IFloorBookEngine.SellOut memory r, IFloorBookEngine.SellEv memory e) internal {
        uint256[4] memory noMs;
        emit Trade(
            id,
            address(this),
            address(this),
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
        Cr.emitRefs(id, address(this));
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


    function _err(uint8 e) internal pure {
        if (e == 0) return;
        bytes4[23] memory sel = [
            IFloorAmm.OfficeNotMember.selector,
            IFloorAmm.OfficeNotController.selector,
            IFloorAmm.OfficeFull.selector,
            IFloorAmm.OfficeAlreadyMember.selector,
            IFloorAmm.OfficeShareSum.selector,
            IFloorAmm.OfficeOverShare.selector,
            IFloorAmm.OfficeNoCash.selector,
            IFloorAmm.OfficePositions.selector,
            IFloorAmm.OfficeZeroAmount.selector,
            IFloorAmm.OfficeZeroUnits.selector,
            IFloorAmm.OfficeZeroValue.selector,
            IFloorAmm.OfficeNotHeld.selector,
            IFloorAmm.OfficeMergeSize.selector,
            IFloorAmm.OfficeNotMergeable.selector,
            IFloorAmm.OfficeMergeMismatch.selector,
            IFloorAmm.OfficeNotSeller.selector,
            IFloorAmm.OfficeWrongQuote.selector,
            IFloorAmm.OfficeControllerLeaves.selector,
            IFloorAmm.OfficeSlippage.selector,
            IFloorAmm.OfficeOverflow.selector,
            IFloorAmm.OfficeExists.selector,
            IFloorAmm.OfficeMergeLocked.selector,
            IFloorAmm.OfficeNoMerge.selector
        ];
        bytes4 s = sel[e - 1];
        assembly ("memory-safe") {
            mstore(0, s)
            revert(0, 4)
        }
    }
}
