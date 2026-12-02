// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {SafeERC20} from "@openzeppelin/contracts/token/ERC20/utils/SafeERC20.sol";
import {IFloorAmm} from "../interfaces/IFloorAmm.sol";
import {FloorRewards as Rw} from "../libraries/FloorRewards.sol";
import {FloorStorage} from "../FloorStorage.sol";
import {FloorBookStorage as S} from "./storage/FloorBookStorage.sol";
import {FloorDealEscrowV2 as De} from "./math/FloorDealEscrowV2.sol";
import {FloorDealEscrowV3 as D3} from "./math/FloorDealEscrowV3.sol";



abstract contract FloorAmmDealEscrowBaseV2 is FloorStorage {

    uint256 internal constant ESCROW_TOKEN_SCALE = 1e12;

    function _escrowLaunch(uint256 id) internal view returns (S.LaunchV2 storage L) {
        L = S.layout().launches[id];
        if (L.token == address(0)) revert IFloorAmm.UnknownLaunch();
    }

    function _marketCap(S.LaunchV2 storage L) internal view returns (uint256 m) {
        bool ok;
        (ok, m) = De.marketCap(L.sqrtP, IERC20(L.token).totalSupply() / ESCROW_TOKEN_SCALE);
        if (!ok) revert IFloorAmm.Overflow();
    }

    function _escrowErr(uint8 e) internal pure {
        if (e == 0) return;
        if (e == De.E_STEPS) revert IFloorAmm.DealEscrowSteps();
        if (e == De.E_EXPIRY) revert IFloorAmm.DealEscrowExpiry();
        if (e == De.E_TARGET) revert IFloorAmm.DealEscrowTarget();
        if (e == De.E_NOT_ARMED) revert IFloorAmm.DealEscrowNotArmed();
        if (e == De.E_TOO_SOON) revert IFloorAmm.DealEscrowTooSoon();
        if (e == De.E_DONE) revert IFloorAmm.DealEscrowDone();
        if (e == De.E_EXPIRED) revert IFloorAmm.DealEscrowExpired();
        if (e == De.E_NOT_EXPIRED) revert IFloorAmm.DealEscrowNotExpired();
        if (e == D3.E_AGENCY) revert IFloorAmm.DealEscrowAgency();
        if (e == D3.E_PROOF_NOT_REQUIRED) revert IFloorAmm.DealEscrowProofNotRequired();
        if (e == D3.E_PROOF_STATE) revert IFloorAmm.DealEscrowProofState();
        if (e == D3.E_WINDOW_CLOSED) revert IFloorAmm.DealEscrowWindowClosed();
        if (e == D3.E_NO_OBJECTION_LEFT) revert IFloorAmm.DealEscrowNoObjectionLeft();
        if (e == D3.E_NOT_PROVEN) revert IFloorAmm.DealEscrowNotProven();
        revert IFloorAmm.Overflow();
    }

    function _escrowOf(bytes32 id) internal view returns (S.DealEscrowV2 storage e) {
        e = S.layout().dealEscrows[id];
        if (e.launchId == 0) revert IFloorAmm.UnknownLaunch();
    }

    function _escrowStep(bytes32 id, uint8 step) internal view returns (S.DealEscrowV2 storage e, bool released) {
        e = _escrowOf(id);
        if (step >= e.n) revert IFloorAmm.DealEscrowSteps();
        released = (e.released & (uint8(1) << step)) != 0 || e.refunded;
    }


    function _escrowPay(address q, address to, uint256 amount) internal {
        if (amount == 0 || Rw.tryTransfer(q, to, amount)) return;
        Rw.owePayout(to, q, amount);
    }
}



abstract contract FloorAmmDealProofV3 is FloorAmmDealEscrowBaseV2 {
    using SafeERC20 for IERC20;



    function dealEscrowCancel(bytes32 id) external nonReentrant {
        S.DealEscrowV2 storage e = _escrowOf(id);
        uint8 by;

        if (msg.sender == e.launcher && e.cancel & De.CANCEL_BY_LAUNCHER == 0) by = De.CANCEL_BY_LAUNCHER;
        else if (msg.sender == e.kol) by = De.CANCEL_BY_KOL;
        else if (msg.sender == e.launcher) by = De.CANCEL_BY_LAUNCHER;
        else revert IFloorAmm.DealEscrowNotParty();
        uint256[] memory a = new uint256[](e.n);
        for (uint256 i; i < a.length; ++i) a[i] = e.amounts[i];
        (uint8 err, uint8 agreed, uint256 back) = De.checkCancel(e.cancel, by, e.released, e.refunded, a);
        _escrowErr(err);
        e.cancel = agreed;
        emit IFloorAmm.DealEscrowCancelAgreed(e.launchId, id, e.ref32, msg.sender, by, agreed);
        if (back == 0) return;
        e.refunded = true;
        address asset = e.asset;
        S.layout().held[asset] -= back;
        if (e.isToken) IERC20(asset).safeTransfer(e.launcher, back);
        else _escrowPay(asset, e.launcher, back);
        emit IFloorAmm.DealEscrowCancelled(e.launchId, id, e.ref32, e.launcher, back);
    }


    function dealEscrowMarketCap(uint256 launchId) external view returns (uint256) {
        return _marketCap(_escrowLaunch(launchId));
    }

    function dealEscrowOf(bytes32 id) external view returns (IFloorAmm.DealEscrowView memory r) {
        S.DealEscrowV2 storage e = S.layout().dealEscrows[id];
        r.launchId = e.launchId;
        r.launcher = e.launcher;
        r.kol = e.kol;
        r.asset = e.asset;
        r.isToken = e.isToken;
        r.n = e.n;
        r.released = e.released;
        r.refunded = e.refunded;
        r.cancel = e.cancel;
        r.feeBps = e.feeBps;
        r.expiry = e.expiry;
        r.ref32 = e.ref32;
        r.targets = e.targets;
        r.amounts = e.amounts;
        r.armedAt = e.armedAt;
        r.armedBlock = e.armedBlock;
    }
    function dealEscrowSubmitProof(bytes32 id, uint8 step, bytes32 proofHash) external nonReentrant {
        if (msg.sender != _escrowOf(id).kol) revert IFloorAmm.DealEscrowNotParty();
        (S.DealEscrowV2 storage e, bool released) = _escrowStep(id, step);
        (uint8 err, uint8 next, int256 ends) = D3.checkSubmit(e.proof[step], released, int256(block.timestamp), e.expiry);
        _escrowErr(err);
        e.proof[step] = next;
        e.proofEnds[step] = int64(ends);
        e.proofHash[step] = proofHash;
        emit IFloorAmm.DealEscrowProofSubmitted(e.launchId, id, e.ref32, step, proofHash, next, int64(ends));
    }

    function dealEscrowObject(bytes32 id, uint8 step) external nonReentrant {
        if (msg.sender != _escrowOf(id).launcher) revert IFloorAmm.DealEscrowNotParty();
        (S.DealEscrowV2 storage e, bool released) = _escrowStep(id, step);
        (uint8 err, uint8 next) = D3.checkObject(e.proof[step], e.proofEnds[step], released, int256(block.timestamp));
        _escrowErr(err);
        e.proof[step] = next;
        emit IFloorAmm.DealEscrowProofObjected(e.launchId, id, e.ref32, step);
    }
}
