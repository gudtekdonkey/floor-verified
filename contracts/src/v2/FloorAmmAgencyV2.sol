// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {SafeERC20} from "@openzeppelin/contracts/token/ERC20/utils/SafeERC20.sol";
import {IFloorAmm} from "../interfaces/IFloorAmm.sol";
import {FloorRewards as Rw} from "../libraries/FloorRewards.sol";
import {FloorAmmDealEscrowBaseV2} from "./FloorAmmDealEscrowBaseV2.sol";
import {FloorBookStorage as S} from "./storage/FloorBookStorage.sol";
import {FloorCreditV2 as Cr} from "./engines/FloorCreditV2.sol";
import {FloorDealEscrowV2 as De} from "./math/FloorDealEscrowV2.sol";
import {FloorDealEscrowV3 as D3} from "./math/FloorDealEscrowV3.sol";
import {FloorDealAgency as Ag} from "./math/FloorDealAgency.sol";









contract FloorAmmAgencyV2 is FloorAmmDealEscrowBaseV2 {
    using SafeERC20 for IERC20;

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



    function _deal(bytes32 id) private view returns (S.AgencyDealV1 storage d) {
        d = S.layout().agencyDeals[id];
        if (d.launchId == 0) revert IFloorAmm.UnknownLaunch();
    }

    function _err(uint8 e) private pure {
        if (e == Ag.E_ROSTER) revert IFloorAmm.AgencyRoster();
        if (e == Ag.E_STATE) revert IFloorAmm.AgencyState();
        if (e == Ag.E_REQUIRED) revert IFloorAmm.AgencyRequired();
        _escrowErr(e);
    }

    function _amounts(S.AgencyDealV1 storage d) private view returns (uint256[] memory a) {
        a = new uint256[](d.n);
        for (uint256 i; i < a.length; ++i) a[i] = d.amounts[i];
    }

    function _bps(S.AgencyDealV1 storage d) private view returns (uint16[] memory b) {
        b = new uint16[](d.nKols);
        for (uint256 i; i < b.length; ++i) b[i] = d.kolBps[i];
    }


    function _rosterVolume(S.AgencyDealV1 storage d) private view returns (uint256) {
        uint256 n = d.nKols;
        uint256[] memory v = new uint256[](n);
        mapping(address => uint256) storage rv = S.layout().refVolume[d.launchId];
        for (uint256 i; i < n; ++i) v[i] = rv[d.kols[i]];
        return Ag.rosterVolume(v);
    }


    function _stepValue(S.AgencyDealV1 storage d, uint8 kind) private view returns (uint256) {
        if (kind == D3.STEP_MCAP) return _marketCap(_escrowLaunch(d.launchId));
        if (kind == D3.STEP_VOLUME) return D3.volumeSince(_rosterVolume(d), d.volAtLock);
        return 0;
    }


    function _tiers(address agency) private view returns (address[3] memory tr, bool[3] memory present) {
        tr = Rw.store().traderRefs[agency];
        present = D3.refPresent([tr[0] != address(0), tr[1] != address(0), tr[2] != address(0)]);
        for (uint256 i; i < 3; ++i) if (!present[i]) tr[i] = address(0);
    }



    function agencyDealOpen(uint256 launchId, address agency, bytes32 ref32, bool assetIsToken, IFloorAmm.AgencyTerms calldata t)
        external
        payable
        nonReentrant
        returns (bytes32 id)
    {
        S.LaunchV2 storage L = _escrowLaunch(launchId);
        if (msg.sender != L.creator) revert IFloorAmm.NotCreator();
        uint256 n = t.kinds.length;
        if (t.targets.length != n || t.amounts.length != n || uint256(t.proofMask) >> (n < 8 ? n : 8) != 0) {
            revert IFloorAmm.DealEscrowSteps();
        }
        (uint8 err, uint256 total) = Ag.checkOpenAgency(
            t.kinds, t.targets, t.amounts, t.agencyBps, bytes32(uint256(uint160(agency))), bytes32(uint256(uint160(msg.sender))), t.nRequired, t.requiredHash, int256(block.timestamp), t.expiry
        );
        _err(err);
        id = keccak256(abi.encode(launchId, agency, ref32));
        S.AgencyDealV1 storage d = S.layout().agencyDeals[id];
        if (d.launchId != 0) revert IFloorAmm.DealEscrowDone();
        address asset = assetIsToken ? L.token : L.quote;
        _pull(asset, total);
        S.layout().held[asset] += total;
        d.launchId = launchId;
        d.launcher = msg.sender;
        d.n = uint8(n);
        d.isToken = assetIsToken;
        d.feeBps = De.FEE_BPS;
        d.agencyBps = t.agencyBps;
        d.status = Ag.STATUS_OFFERED;
        d.nRequired = t.nRequired;
        d.agency = agency;
        d.expiry = t.expiry;
        d.asset = asset;
        d.ref32 = ref32;
        d.requiredHash = t.requiredHash;
        for (uint256 i; i < n; ++i) {
            d.targets[i] = t.targets[i];
            d.amounts[i] = t.amounts[i];
            d.kinds[i] = t.kinds[i];
            d.proof[i] = D3.proofInitial((uint256(t.proofMask) >> i) & 1 != 0);
        }
        emit IFloorAmm.AgencyDealOpened(launchId, id, msg.sender, agency, ref32, asset, assetIsToken, uint8(n), d.targets, d.amounts, total, t.expiry);
        emit IFloorAmm.AgencyDealTerms(launchId, id, d.kinds, t.proofMask, t.agencyBps, De.FEE_BPS, t.requiredHash, t.nRequired);
    }


    function _pull(address asset, uint256 total) private {
        if (asset == NATIVE_QUOTE) {
            if (msg.value != total) revert IFloorAmm.BadValue();
            return;
        }
        if (msg.value != 0) revert IFloorAmm.BadValue();
        uint256 b0 = IERC20(asset).balanceOf(address(this));
        IERC20(asset).safeTransferFrom(msg.sender, address(this), total);
        if (IERC20(asset).balanceOf(address(this)) - b0 != total) revert IFloorAmm.DealEscrowFunding();
    }


    function _back(S.AgencyDealV1 storage d, uint256 back) private {
        address asset = d.asset;
        S.layout().held[asset] -= back;
        if (d.isToken) IERC20(asset).safeTransfer(d.launcher, back);
        else _escrowPay(asset, d.launcher, back);
    }

    function agencyDealWithdraw(bytes32 id) external nonReentrant {
        S.AgencyDealV1 storage d = _deal(id);
        if (msg.sender != d.launcher) revert IFloorAmm.DealEscrowNotParty();
        (uint8 err, uint256 back) = Ag.checkWithdraw(d.status, d.end, _amounts(d));
        _err(err);
        d.end = Ag.END_WITHDRAWN;
        _back(d, back);
        emit IFloorAmm.AgencyDealEnded(d.launchId, id, Ag.END_WITHDRAWN, back);
    }



    function agencyDealSetRoster(bytes32 id, address[] calldata kols, uint16[] calldata kolBps, uint16 requiredMask) external nonReentrant {
        S.AgencyDealV1 storage d = _deal(id);
        if (msg.sender != d.agency) revert IFloorAmm.DealEscrowNotParty();
        uint256 n = kols.length;
        {
            bytes32[] memory k = new bytes32[](n);
            for (uint256 i; i < n; ++i) k[i] = bytes32(uint256(uint160(kols[i])));
            _err(
                Ag.checkRoster(
                    d.status, d.end, int256(block.timestamp), d.expiry, bytes32(uint256(uint160(d.agency))), bytes32(uint256(uint160(d.launcher))), k, kolBps, requiredMask, d.nRequired, d.requiredHash
                )
            );
        }
        for (uint256 i; i < n; ++i) {
            d.kols[i] = kols[i];
            d.kolBps[i] = kolBps[i];
        }
        d.nKols = uint8(n);
        d.requiredMask = requiredMask;
        d.status = Ag.STATUS_LOCKED;
        d.lockedAt = int64(int256(block.timestamp));
        uint256 dn = d.n;
        int256 upfront = -1;
        bool volume;
        for (uint256 i; i < dn; ++i) {
            uint8 k = d.kinds[i];
            if (k == D3.STEP_VOLUME) volume = true;

            else if (k == D3.STEP_UPFRONT && d.proof[i] == D3.PROOF_NONE) upfront = int256(i);
        }
        uint256 vol = volume ? _rosterVolume(d) : 0;
        d.volAtLock = vol;
        emit IFloorAmm.AgencyDealRoster(d.launchId, id, uint8(n), d.kols, d.kolBps, requiredMask, d.lockedAt, vol);
        if (upfront >= 0) _release(id, d, uint8(uint256(upfront)));
    }


    function agencyDealLeave(bytes32 id) external nonReentrant {
        S.AgencyDealV1 storage d = _deal(id);
        _err(Ag.checkLeave(d.status, d.end, d.released, d.n));
        uint256 n = d.nKols;
        uint256 place = n;
        for (uint256 i; i < n; ++i) {
            if (d.kols[i] == msg.sender && d.kolBps[i] != 0) {
                place = i;
                break;
            }
        }
        if (place == n) revert IFloorAmm.AgencyRoster();
        (uint8 err, uint16[10] memory out) = Ag.leaveRoster(_bps(d), place);
        _err(err);
        d.kolBps = out;
        emit IFloorAmm.AgencyDealLeft(d.launchId, id, uint8(place), msg.sender, out);
    }



    function agencyDealArm(bytes32 id, uint8 step) external nonReentrant {
        S.AgencyDealV1 storage d = _deal(id);
        _err(Ag.checkLocked(d.status, d.end));
        if (step >= d.n) revert IFloorAmm.DealEscrowSteps();
        uint8 kind = d.kinds[step];
        uint256 v = _stepValue(d, kind);
        int256 now_ = int256(block.timestamp);
        _escrowErr(D3.checkArmV3(kind, d.released & (uint8(1) << step) != 0, d.armedAt[step], now_, d.expiry, v, d.targets[step]));
        d.armedAt[step] = int64(now_);
        d.armedBlock[step] = uint64(block.number);
        emit IFloorAmm.AgencyDealArmed(d.launchId, id, step, v, int64(now_));
    }

    function agencyDealRelease(bytes32 id, uint8 step) external nonReentrant {
        _release(id, _deal(id), step);
    }


    function _decide(S.AgencyDealV1 storage d, uint8 step, bool[3] memory present) private view returns (uint256 value, Ag.Release memory r) {
        _err(Ag.checkLocked(d.status, d.end));
        if (step >= d.n) revert IFloorAmm.DealEscrowSteps();
        D3.ReleaseIn memory a;
        a.kind = d.kinds[step];
        a.released = d.released & (uint8(1) << step) != 0;
        a.armedAt = d.armedAt[step];
        a.proof = d.proof[step];
        a.proofEnds = d.proofEnds[step];
        a.now_ = int256(block.timestamp);
        a.expiry = d.expiry;
        a.value = value = _stepValue(d, a.kind);
        a.target = d.targets[step];
        a.amount = d.amounts[step];
        a.feeBps = d.feeBps;
        (uint8 err,) = D3.checkReleaseV3(a);
        _err(err);
        uint8 e2;
        (e2, r) = Ag.splitAgencyRelease(a.amount, d.feeBps, d.agencyBps, present, _bps(d));
        _err(e2);
    }

    function _release(bytes32 id, S.AgencyDealV1 storage d, uint8 step) private {
        (address[3] memory tr, bool[3] memory present) = _tiers(d.agency);
        (uint256 value, Ag.Release memory r) = _decide(d, step, present);
        uint256 amount = d.amounts[step];
        d.released |= uint8(1) << step;
        address asset = d.asset;
        S.Layout storage v = S.layout();
        v.held[asset] -= amount;
        {
            Rw.Store storage rs = Rw.store();
            uint256 toRefs;
            for (uint256 i; i < 3; ++i) {
                if (r.refs[i] == 0) {
                    tr[i] = address(0);
                    continue;
                }
                Rw.Owed storage o = rs.owed[tr[i]][asset];
                o.traderRef = Cr.add(o.traderRef, r.refs[i]);
                toRefs += r.refs[i];
            }
            if (toRefs != 0) rs.owedTotal[asset] += toRefs;
        }
        if (r.feeRest != 0) {
            if (d.isToken) {
                address to = _s().treasury;
                if (to == address(0)) revert IFloorAmm.TreasuryUnset();
                IERC20(asset).safeTransfer(to, r.feeRest);
            } else {
                S.RewardsV2 storage R = v.rewards[d.launchId];
                R.platformOwed = Cr.add(R.platformOwed, r.feeRest);
                v.held[asset] += r.feeRest;
            }
        }
        emit IFloorAmm.AgencyDealReleased(
            d.launchId, id, step, d.kinds[step], amount, r.fee, tr, r.refs, r.feeRest, r.agency + r.dust, r.parts, r.dust, value
        );
        _pushAll(id, d, asset, r);
    }


    function _pushAll(bytes32 id, S.AgencyDealV1 storage d, address asset, Ag.Release memory r) private {
        uint256 cap = asset == NATIVE_QUOTE ? Ag.NATIVE_PUSH_GAS : Ag.TOKEN_PUSH_GAS;
        uint256 launchId = d.launchId;
        _push(launchId, id, Ag.PLACE_AGENCY, d.agency, asset, r.agency + r.dust, cap);
        uint256 n = r.n;
        for (uint256 k; k < n; ++k) {
            if (r.parts[k] != 0) _push(launchId, id, uint8(k), d.kols[k], asset, r.parts[k], cap);
        }
    }

    function _push(uint256 launchId, bytes32 id, uint8 place, address to, address asset, uint256 amount, uint256 cap) private {
        if (amount == 0) return;

        if (gasleft() < cap + cap / 63 + 20_000) revert IFloorAmm.AgencyGas();
        bool ok;
        if (asset == NATIVE_QUOTE) {
            assembly ("memory-safe") {
                ok := call(cap, to, amount, 0, 0, 0, 0)
            }
        } else {
            bytes memory data = abi.encodeWithSelector(0xa9059cbb, to, amount);
            assembly ("memory-safe") {
                mstore(0x00, 0)
                let success := call(cap, asset, 0, add(data, 0x20), mload(data), 0x00, 0x20)
                let rs := returndatasize()
                ok := and(success, or(iszero(rs), and(gt(rs, 31), eq(mload(0x00), 1))))
            }
        }
        if (!ok) Rw.owePayout(to, asset, amount);
        emit IFloorAmm.AgencyDealPaid(launchId, id, place, to, amount, !ok);
    }



    function agencyDealRefund(bytes32 id) external nonReentrant {
        S.AgencyDealV1 storage d = _deal(id);
        (uint8 err, uint256 back) = Ag.checkRefundAgency(d.status, d.end, d.released, _amounts(d), int256(block.timestamp), d.expiry);
        _err(err);
        d.end = Ag.END_REFUNDED;
        _back(d, back);
        emit IFloorAmm.AgencyDealEnded(d.launchId, id, Ag.END_REFUNDED, back);
    }

    function agencyDealCancel(bytes32 id) external nonReentrant {
        S.AgencyDealV1 storage d = _deal(id);
        uint8 by;
        if (msg.sender == d.launcher) by = Ag.CANCEL_BY_LAUNCHER;
        else if (msg.sender == d.agency) by = Ag.CANCEL_BY_AGENCY;
        else revert IFloorAmm.DealEscrowNotParty();
        (uint8 err, uint8 agreed, uint256 back) = Ag.checkCancelAgency(d.status, d.end, d.cancel, by, d.released, _amounts(d));
        _err(err);
        d.cancel = agreed;
        emit IFloorAmm.AgencyDealCancel(d.launchId, id, by, agreed);
        if (back == 0) return;
        d.end = Ag.END_CANCELLED;
        _back(d, back);
        emit IFloorAmm.AgencyDealEnded(d.launchId, id, Ag.END_CANCELLED, back);
    }



    function agencyDealSubmitProof(bytes32 id, uint8 step, bytes32 proofHash) external nonReentrant {
        S.AgencyDealV1 storage d = _deal(id);
        if (msg.sender != d.agency) revert IFloorAmm.DealEscrowNotParty();
        _err(Ag.checkLocked(d.status, d.end));
        if (step >= d.n) revert IFloorAmm.DealEscrowSteps();
        (uint8 err, uint8 next, int256 ends) = D3.checkSubmit(d.proof[step], d.released & (uint8(1) << step) != 0, int256(block.timestamp), d.expiry);
        _err(err);
        d.proof[step] = next;
        d.proofEnds[step] = int64(ends);
        d.proofHash[step] = proofHash;
        emit IFloorAmm.AgencyDealProof(d.launchId, id, step, next, msg.sender, proofHash, int64(ends));
    }

    function agencyDealObject(bytes32 id, uint8 step) external nonReentrant {
        S.AgencyDealV1 storage d = _deal(id);
        if (msg.sender != d.launcher) revert IFloorAmm.DealEscrowNotParty();
        _err(Ag.checkLocked(d.status, d.end));
        if (step >= d.n) revert IFloorAmm.DealEscrowSteps();
        (uint8 err, uint8 next) = D3.checkObject(d.proof[step], d.proofEnds[step], d.released & (uint8(1) << step) != 0, int256(block.timestamp));
        _err(err);
        d.proof[step] = next;
        emit IFloorAmm.AgencyDealProof(d.launchId, id, step, next, msg.sender, d.proofHash[step], d.proofEnds[step]);
    }



    function agencyDealOf(bytes32 id) external view returns (IFloorAmm.AgencyDealView memory r) {
        S.AgencyDealV1 storage d = S.layout().agencyDeals[id];
        r.launchId = d.launchId;
        r.launcher = d.launcher;
        r.agency = d.agency;
        r.asset = d.asset;
        r.isToken = d.isToken;
        r.n = d.n;
        r.released = d.released;
        r.status = d.status;
        r.end = d.end;
        r.cancel = d.cancel;
        r.feeBps = d.feeBps;
        r.agencyBps = d.agencyBps;
        r.nKols = d.nKols;
        r.nRequired = d.nRequired;
        r.requiredMask = d.requiredMask;
        r.expiry = d.expiry;
        r.lockedAt = d.lockedAt;
        r.ref32 = d.ref32;
        r.requiredHash = d.requiredHash;
        r.targets = d.targets;
        r.amounts = d.amounts;
        r.kinds = d.kinds;
        r.armedAt = d.armedAt;
        r.proof = d.proof;
        r.proofEnds = d.proofEnds;
        r.proofHash = d.proofHash;
        r.volAtLock = d.volAtLock;
        r.kols = d.kols;
        r.kolBps = d.kolBps;
        r.state = Ag.agencyState(d.status, d.end, d.released, d.n, int256(block.timestamp), d.expiry, false);
    }

    function agencyDealSplit(bytes32 id, uint8 step)
        external
        view
        returns (uint256 fee, uint256[3] memory refs, uint256 feeRest, uint256 agencyTotal, uint256[10] memory parts)
    {
        S.AgencyDealV1 storage d = _deal(id);
        if (step >= d.n) revert IFloorAmm.DealEscrowSteps();
        (, bool[3] memory present) = _tiers(d.agency);
        (uint8 err, Ag.Release memory r) = Ag.splitAgencyRelease(d.amounts[step], d.feeBps, d.agencyBps, present, _bps(d));
        _err(err);
        return (r.fee, r.refs, r.feeRest, r.agency + r.dust, r.parts);
    }
}
