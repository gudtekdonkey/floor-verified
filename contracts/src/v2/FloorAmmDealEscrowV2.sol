// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {SafeERC20} from "@openzeppelin/contracts/token/ERC20/utils/SafeERC20.sol";
import {IFloorAmm} from "../interfaces/IFloorAmm.sol";
import {FloorAmmDealEscrowBaseV2} from "./FloorAmmDealEscrowBaseV2.sol";
import {FloorRewards as Rw} from "../libraries/FloorRewards.sol";
import {FloorBookStorage as S} from "./storage/FloorBookStorage.sol";
import {FloorCreditV2 as Cr} from "./engines/FloorCreditV2.sol";
import {FloorDealEscrowV2 as De} from "./math/FloorDealEscrowV2.sol";
import {FloorDealEscrowV3 as D3} from "./math/FloorDealEscrowV3.sol";









abstract contract FloorAmmDealEscrowV2 is FloorAmmDealEscrowBaseV2 {
    using SafeERC20 for IERC20;


    function dealEscrowOpen(uint256 launchId, address kol, bytes32 ref32, bool assetIsToken, uint256[] calldata targets, uint256[] calldata amounts, int64 expiry)
        external
        payable
        nonReentrant
        returns (bytes32 id)
    {
        _escrowCreator(launchId);
        (uint8 err, uint256 total) = De.checkOpen(targets, amounts, int256(block.timestamp), expiry);
        _escrowErr(err);
        (id,) = _escrowNew(launchId, kol, ref32, assetIsToken, targets, amounts, expiry, total);
    }

    function _escrowCreator(uint256 launchId) private view {
        if (msg.sender != _escrowLaunch(launchId).creator) revert IFloorAmm.NotCreator();
    }


    function _escrowNew(uint256 launchId, address kol, bytes32 ref32, bool assetIsToken, uint256[] calldata targets, uint256[] calldata amounts, int64 expiry, uint256 total)
        private
        returns (bytes32 id, S.DealEscrowV2 storage e)
    {
        S.LaunchV2 storage L = _escrowLaunch(launchId);
        id = keccak256(abi.encode(launchId, kol, ref32));
        e = S.layout().dealEscrows[id];
        if (e.launchId != 0) revert IFloorAmm.DealEscrowDone();
        address asset = assetIsToken ? L.token : L.quote;
        _escrowPull(asset, total);
        S.layout().held[asset] += total;
        e.launchId = launchId;
        e.launcher = msg.sender;
        e.n = uint8(targets.length);
        e.isToken = assetIsToken;
        e.feeBps = De.FEE_BPS;
        e.expiry = expiry;
        e.kol = kol;
        e.asset = asset;
        e.ref32 = ref32;
        for (uint256 i; i < targets.length; ++i) {
            e.targets[i] = targets[i];
            e.amounts[i] = amounts[i];
        }
        emit IFloorAmm.DealEscrowOpened(launchId, id, msg.sender, kol, ref32, asset, assetIsToken, targets, amounts, total, expiry);
    }


    function _escrowPull(address asset, uint256 total) private {
        if (asset == NATIVE_QUOTE) {
            if (msg.value != total) revert IFloorAmm.BadValue();
            return;
        }
        if (msg.value != 0) revert IFloorAmm.BadValue();
        uint256 b0 = IERC20(asset).balanceOf(address(this));
        IERC20(asset).safeTransferFrom(msg.sender, address(this), total);
        if (IERC20(asset).balanceOf(address(this)) - b0 != total) revert IFloorAmm.DealEscrowFunding();
    }

    function dealEscrowArm(bytes32 id, uint8 step) external nonReentrant {
        S.DealEscrowV2 storage e = _escrowOf(id);
        if (e.version == 3) revert IFloorAmm.DealEscrowVersion();
        if (step >= e.n) revert IFloorAmm.DealEscrowSteps();
        uint256 m = _marketCap(_escrowLaunch(e.launchId));
        int256 now_ = int256(block.timestamp);
        bool released = (e.released & (uint8(1) << step)) != 0 || e.refunded;
        _escrowErr(De.checkArm(released, e.armedAt[step], now_, e.expiry, m, e.targets[step]));
        e.armedAt[step] = int64(now_);
        e.armedBlock[step] = uint64(block.number);
        emit IFloorAmm.DealEscrowArmed(e.launchId, id, e.ref32, step, m, int64(now_), uint64(block.number));
    }

    function dealEscrowRelease(bytes32 id, uint8 step) external nonReentrant {
        S.DealEscrowV2 storage e = _escrowOf(id);
        if (e.version == 3) revert IFloorAmm.DealEscrowVersion();
        if (step >= e.n) revert IFloorAmm.DealEscrowSteps();
        S.LaunchV2 storage L = _escrowLaunch(e.launchId);
        uint256 m = _marketCap(L);
        bool released = (e.released & (uint8(1) << step)) != 0 || e.refunded;
        (uint8 err, uint256 fee, uint256 kolPart) =
            De.checkRelease(released, e.armedAt[step], int256(block.timestamp), e.expiry, m, e.targets[step], e.amounts[step]);
        _escrowErr(err);
        e.released |= uint8(1) << step;
        address asset = e.asset;
        S.Layout storage v = S.layout();
        v.held[asset] -= kolPart + fee;
        if (e.isToken) {
            address to = _s().treasury;
            if (to == address(0)) revert IFloorAmm.TreasuryUnset();
            IERC20(asset).safeTransfer(e.kol, kolPart);
            IERC20(asset).safeTransfer(to, fee);
        } else {
            S.RewardsV2 storage R = v.rewards[e.launchId];
            R.platformOwed = Cr.add(R.platformOwed, fee);
            v.held[asset] += fee;
            _escrowPay(asset, e.kol, kolPart);
        }
        emit IFloorAmm.DealEscrowReleased(e.launchId, id, e.ref32, step, e.kol, kolPart + fee, fee, m);
    }

    function dealEscrowRefund(bytes32 id) external nonReentrant {
        S.DealEscrowV2 storage e = _escrowOf(id);
        uint256[] memory a = new uint256[](e.n);
        for (uint256 i; i < a.length; ++i) a[i] = e.amounts[i];
        (uint8 err, uint256 back) = De.checkRefund(e.released, e.refunded, a, int256(block.timestamp), e.expiry);
        _escrowErr(err);
        e.refunded = true;
        address asset = e.asset;
        S.layout().held[asset] -= back;
        if (e.isToken) IERC20(asset).safeTransfer(e.launcher, back);
        else _escrowPay(asset, e.launcher, back);
        emit IFloorAmm.DealEscrowRefunded(e.launchId, id, e.ref32, e.launcher, back);
    }






    function dealEscrowOpenV3(uint256 launchId, address kol, bytes32 ref32, bool assetIsToken, IFloorAmm.DealTermsV3 calldata t)
        external
        payable
        nonReentrant
        returns (bytes32 id)
    {
        _escrowCreator(launchId);
        uint256 n = t.kinds.length;
        if (t.targets.length != n || t.amounts.length != n || uint256(t.proofMask) >> (n < 8 ? n : 8) != 0) {
            revert IFloorAmm.DealEscrowSteps();
        }
        (uint8 err, uint256 total) =
            D3.checkOpenV3(t.kinds, t.targets, t.amounts, t.agencyBps, t.agency != address(0), int256(block.timestamp), t.expiry);
        _escrowErr(err);
        S.DealEscrowV2 storage e;
        (id, e) = _escrowNew(launchId, kol, ref32, assetIsToken, t.targets, t.amounts, t.expiry, total);
        e.version = 3;
        e.agency = t.agency;
        e.agencyBps = t.agencyBps;
        for (uint256 i; i < n; ++i) {
            e.kinds[i] = t.kinds[i];
            e.proof[i] = D3.proofInitial(t.proofMask & (uint8(1) << i) != 0);
        }

        uint256 vol;
        for (uint256 i; i < n; ++i) {
            if (t.kinds[i] == D3.STEP_VOLUME) {
                vol = S.layout().refVolume[launchId][kol];
                break;
            }
        }
        e.volAtLock = vol;
        emit IFloorAmm.DealEscrowTermsV3(launchId, id, ref32, t.kinds, t.proofMask, t.agency, t.agencyBps, vol);


        for (uint256 i; i < n; ++i) {
            if (D3.releasesAtLock(t.kinds[i], t.proofMask & (uint8(1) << i) != 0)) _releaseV3(id, uint8(i));
        }
    }


    function _stepValue(S.DealEscrowV2 storage e, uint8 kind) private view returns (uint256) {
        if (kind == D3.STEP_MCAP) return _marketCap(_escrowLaunch(e.launchId));
        if (kind == D3.STEP_VOLUME) return D3.volumeSince(S.layout().refVolume[e.launchId][e.kol], e.volAtLock);
        return 0;
    }

    function dealEscrowArmV3(bytes32 id, uint8 step) external nonReentrant {
        (S.DealEscrowV2 storage e, bool released) = _escrowStep(id, step);
        uint8 kind = e.kinds[step];
        uint256 v = _stepValue(e, kind);
        int256 now_ = int256(block.timestamp);
        _escrowErr(D3.checkArmV3(kind, released, e.armedAt[step], now_, e.expiry, v, e.targets[step]));
        e.armedAt[step] = int64(now_);
        e.armedBlock[step] = uint64(block.number);
        emit IFloorAmm.DealEscrowArmed(e.launchId, id, e.ref32, step, v, int64(now_), uint64(block.number));
    }

    function dealEscrowReleaseV3(bytes32 id, uint8 step) external nonReentrant {
        _releaseV3(id, step);
    }


    function _releaseV3(bytes32 id, uint8 step) private {
        (S.DealEscrowV2 storage e, bool released) = _escrowStep(id, step);
        D3.ReleaseIn memory a;
        a.kind = e.kinds[step];
        a.released = released;
        a.armedAt = e.armedAt[step];
        a.proof = e.proof[step];
        a.proofEnds = e.proofEnds[step];
        a.now_ = int256(block.timestamp);
        a.expiry = e.expiry;
        a.value = _stepValue(e, a.kind);
        a.target = e.targets[step];
        a.amount = e.amounts[step];
        a.feeBps = e.feeBps;
        a.agencyBps = e.agencyBps;

        address[3] memory tr = Rw.store().traderRefs[e.kol];
        a.present = D3.refPresent([tr[0] != address(0), tr[1] != address(0), tr[2] != address(0)]);
        (uint8 err, D3.Release memory r) = D3.checkReleaseV3(a);
        _escrowErr(err);
        e.released |= uint8(1) << step;
        for (uint256 i; i < 3; ++i) if (!a.present[i]) tr[i] = address(0);
        _escrowSplit(e, a.amount, r, tr);
        emit IFloorAmm.DealEscrowReleased(e.launchId, id, e.ref32, step, e.kol, a.amount, r.fee, a.value);
        emit IFloorAmm.DealEscrowSplit(e.launchId, id, e.ref32, step, a.kind, e.kol, r.kol, e.agency, r.agency, tr, r.refs, r.feeRest);
    }




    function _escrowSplit(S.DealEscrowV2 storage e, uint256 amount, D3.Release memory r, address[3] memory tr) private {
        address asset = e.asset;
        S.Layout storage v = S.layout();
        v.held[asset] -= amount;
        Rw.Store storage rs = Rw.store();
        uint256 toRefs;
        for (uint256 i; i < 3; ++i) {
            if (r.refs[i] == 0) continue;
            Rw.Owed storage o = rs.owed[tr[i]][asset];
            o.traderRef = Cr.add(o.traderRef, r.refs[i]);
            toRefs += r.refs[i];
        }
        if (toRefs != 0) rs.owedTotal[asset] += toRefs;
        if (e.isToken) {
            address to = _s().treasury;
            if (to == address(0)) revert IFloorAmm.TreasuryUnset();
            if (r.kol != 0) IERC20(asset).safeTransfer(e.kol, r.kol);
            if (r.agency != 0) IERC20(asset).safeTransfer(e.agency, r.agency);
            if (r.feeRest != 0) IERC20(asset).safeTransfer(to, r.feeRest);
            return;
        }
        if (r.feeRest != 0) {
            S.RewardsV2 storage R = v.rewards[e.launchId];
            R.platformOwed = Cr.add(R.platformOwed, r.feeRest);
            v.held[asset] += r.feeRest;
        }
        _escrowPay(asset, e.kol, r.kol);
        _escrowPay(asset, e.agency, r.agency);
    }
}
