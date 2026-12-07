// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {FloorAmmDealProofV3} from "./FloorAmmDealEscrowBaseV2.sol";
import {IFloorAmm} from "../interfaces/IFloorAmm.sol";
import {FloorRewards} from "../libraries/FloorRewards.sol";
import {FloorBookStorage as S} from "./storage/FloorBookStorage.sol";
import {FloorBookTypes as T} from "./FloorBookTypes.sol";
import {FloorBookViews as V} from "./views/FloorBookViews.sol";
import {FloorSlotV2 as Sl} from "./FloorSlotV2.sol";
import {FloorDealFeeV2 as Df} from "./math/FloorDealFeeV2.sol";
import {IFloorTokenV2} from "./engines/FloorCreditV2.sol";



struct OwedLaunchV2 {
    uint256 launchId;
    address quote;
    address token;
    uint256 creator;
    uint256 creatorRef;
    uint256 teamSlot;
    uint256 holder;
    uint256 teamBuy;
    uint256 teamBuyLocked;
    uint64 unlockAt;
    uint256 shareBought;
}


struct OwedQuoteV2 {
    address quote;
    uint256 creator;
    uint256 creatorRef;
    uint256 teamSlot;
    uint256 traderRef;
    uint256 payout;
}



contract FloorAmmViewsV2 is FloorAmmDealProofV3 {
    uint256 internal constant TOKEN_SCALE = 1e12;
    address public immutable nextModule;

    constructor(address next_) {
        nextModule = next_;
    }

    fallback() external payable {

        if (msg.sig == bytes4(keccak256("setTraderListBps(address,uint16)"))) revert();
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




    function teamShareBuyAndClaim(uint256 launchId, uint256 amount, uint256 minTokensOut, uint256 deadline)
        external
        returns (IFloorAmm.BuyResult memory buy, uint256[] memory paid)
    {
        buy = abi.decode(_self(abi.encodeCall(IFloorAmm.teamShareBuy, (launchId, amount, minTokensOut, deadline))), (IFloorAmm.BuyResult));
        uint256[] memory ids = new uint256[](1);
        ids[0] = launchId;
        address[] memory qs = new address[](1);
        qs[0] = S.layout().launches[launchId].quote;
        paid = abi.decode(_self(abi.encodeCall(IFloorAmm.claim, (msg.sender, 4 | 128 | 256, ids, qs))), (uint256[]));
    }


    function _self(bytes memory data) internal returns (bytes memory ret) {
        bool ok;
        (ok, ret) = address(this).delegatecall(data);
        if (!ok) {
            assembly ("memory-safe") {
                revert(add(ret, 32), mload(ret))
            }
        }
    }


    function traderRef(address trader) external view returns (address[3] memory tiers) {
        return FloorRewards.store().traderRefs[trader];
    }

    function launchBook(uint256 launchId) external view returns (T.LaunchBook memory) {
        return V.book(launchId);
    }




    function launchFeeCurve(uint256 launchId) external view returns (T.FeeCurve memory) {
        return V.feeCurve(launchId);
    }


    function teamSlotOf(uint256 launchId) external view returns (T.TeamSlot memory t) {
        S.RewardsV2 storage R = S.layout().rewards[launchId];
        t.teamBuyPart = R.teamBuyPart;
        t.slotWeightPpb = R.slotWeightPpb;
        t.slotShare = R.slotShare;
        t.slotMember = R.slotMember;
        t.slotHandle = R.slotHandle;
        t.slotOwed = R.slotOwed;
        t.slotBoughtOwed = R.slotBoughtOwed;
        for (uint256 i; i < FloorRewards.MAX_MEMBERS; ++i) {
            t.wallet[i] = Sl.member(R, i);
        }
    }

    function launchMilestones(uint256 launchId) external view returns (T.LaunchMs memory) {
        return V.milestones(launchId);
    }

    function holderBook(uint256 launchId) external view returns (T.HolderBookV memory) {
        return V.holderBook(launchId);
    }


    function bidMoney(uint256 launchId) external view returns (uint256) {
        return V.bidMoney(launchId);
    }

    function circulatingOf(uint256 launchId) external view returns (uint256 sCirc, uint256 sBelow, uint256 dead) {
        return V.circulating(launchId);
    }







    function refVolume(uint256 launchId, address referrer) external view returns (uint256) {
        return S.layout().refVolume[launchId][referrer];
    }


    function teamSlotAgencyOf(uint256 launchId, uint8 place) external view returns (address agency, uint16 agencyBps) {
        if (place >= 10) revert IFloorAmm.BadArgument();
        S.RewardsV2 storage R = S.layout().rewards[launchId];
        return (R.slotAgency[place], R.slotAgencyBps[place]);
    }

    function dealEscrowV3Of(bytes32 id) external view returns (IFloorAmm.DealEscrowV3View memory r) {
        S.DealEscrowV2 storage e = S.layout().dealEscrows[id];
        r.version = e.version;
        r.kinds = e.kinds;
        r.proof = e.proof;
        r.proofEnds = e.proofEnds;
        r.proofHash = e.proofHash;
        r.agency = e.agency;
        r.agencyBps = e.agencyBps;
        r.volAtLock = e.volAtLock;
        r.volumeNow = S.layout().refVolume[e.launchId][e.kol];
    }

    function teamShareOf(uint256 launchId, address wallet) external view returns (uint256 claimable, uint256 boughtOwed, uint64 lastDay) {
        S.LaunchV2 storage L = _v2(launchId);
        S.RewardsV2 storage R = S.layout().rewards[launchId];
        if (wallet != address(0)) {
            for (uint256 i; i < FloorRewards.MAX_MEMBERS; ++i) {
                address m = Sl.member(R, i);
                if (m == wallet) claimable += _slotNet(R, i);
                if ((i == 0 ? L.creator : m) == wallet) boughtOwed += R.slotBoughtOwed[i];
            }
        }
        return (claimable, boughtOwed * TOKEN_SCALE, R.teamShareBuyDay);
    }




    function owedV2(address wallet, uint256[] calldata launchIds, address[] calldata quotes_)
        external
        view
        returns (OwedLaunchV2[] memory launches, OwedQuoteV2[] memory quotes)
    {
        launches = new OwedLaunchV2[](launchIds.length);
        for (uint256 i; i < launchIds.length; ++i) {
            launches[i] = _owedLaunch(wallet, launchIds[i]);
        }
        quotes = new OwedQuoteV2[](quotes_.length);
        FloorRewards.Store storage rs = FloorRewards.store();
        for (uint256 j; j < quotes_.length; ++j) {
            address q = quotes_[j];
            FloorRewards.Owed storage o = rs.owed[wallet][q];
            quotes[j] = OwedQuoteV2(q, o.creator, o.creatorRef, o.teamSlot, o.traderRef, rs.payoutOwed[wallet][q]);
        }
    }

    function _owedLaunch(address wallet, uint256 id) internal view returns (OwedLaunchV2 memory r) {
        r.launchId = id;
        S.LaunchV2 storage L = S.layout().launches[id];
        if (L.token == address(0) || wallet == address(0)) return r;
        S.RewardsV2 storage R = S.layout().rewards[id];
        (r.quote, r.token) = (L.quote, L.token);
        if (L.creator == wallet) r.creator = R.creatorOwed;
        for (uint256 i; i < 3; ++i) {
            if (R.creatorRef[i] == wallet) r.creatorRef += R.creatorRefOwed[i];
        }
        (,, uint128 owed,,) = IFloorTokenV2(L.token).positionOf(wallet);
        r.holder = owed;
        r.unlockAt = L.creatorUnlockAt;
        bool due = block.timestamp >= L.creatorUnlockAt;
        uint256[10] memory parts;
        if (R.teamBuyOwed != 0) {
            if (due) parts = _splitPreview(R);
            else if (L.creator == wallet) r.teamBuyLocked = uint256(R.teamBuyOwed) * TOKEN_SCALE;
        }
        for (uint256 i; i < FloorRewards.MAX_MEMBERS; ++i) {
            address m = Sl.member(R, i);
            if (m == wallet) r.teamSlot += _slotNet(R, i);
            if ((i == 0 ? L.creator : m) != wallet) continue;
            if (due) r.teamBuy += uint256(R.teamBuyPart[i]) + parts[i];
            r.shareBought += R.slotBoughtOwed[i];
        }
        (r.teamBuy, r.shareBought) = (r.teamBuy * TOKEN_SCALE, r.shareBought * TOKEN_SCALE);
    }



    function _slotNet(S.RewardsV2 storage R, uint256 i) internal view returns (uint256 net) {
        net = R.slotOwed[i];
        (, uint256 fee,) = Df.dealFee(net, R.slotDealFeeBps[i]);
        net -= fee;
        (, uint256 ap,) = Df.dealFee(net, R.slotAgencyBps[i]);
        net -= ap;
    }


    function _splitPreview(S.RewardsV2 storage R) internal view returns (uint256[10] memory parts) {
        uint32[10] memory w = R.slotWeightPpb;
        uint256 sum;
        for (uint256 i; i < FloorRewards.MAX_MEMBERS; ++i) {
            sum += w[i];
        }
        if (sum == 0) {
            parts[0] = R.teamBuyOwed;
        } else {
            uint256 dust;
            (parts, dust) = FloorRewards.splitMembers(R.teamBuyOwed, w);
            parts[0] += dust;
        }
    }



    function launchCount() external view returns (uint256) {
        return S.layout().launchCount;
    }

    function launchToken(uint256 launchId) external view returns (address) {
        return _v2(launchId).token;
    }

    function launchQuote(uint256 launchId) external view returns (address) {
        return _v2(launchId).quote;
    }


    function launchOf(address token) external view returns (uint256) {
        return S.layout().launchOfToken[token];
    }


    function pairIdOf(uint256 launchId) external view returns (bytes32) {
        _v2(launchId);
        return S.pairId(launchId);
    }


    function launchOfPair(bytes32 pair) external view returns (uint256) {
        return S.layout().launchOfPair[pair];
    }

    function launchState(uint256 launchId) external view returns (IFloorAmm.LaunchView memory) {
        return V.launchView(launchId);
    }


    function launchPricesE36(uint256 launchId) external view returns (uint256 p0E36, uint256 priceE36, uint256 floorE36) {
        return V.pricesE36(launchId);
    }

    function _v2(uint256 id) internal view returns (S.LaunchV2 storage L) {
        L = S.layout().launches[id];
        if (L.token == address(0)) revert IFloorAmm.UnknownLaunch();
    }
}
