// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {BANDS_MAX as BANDS} from "../FloorBandsV2.sol";



library FloorBookStorage {

    bytes32 internal constant LAYOUT_SLOT_V2 = 0xaee77e3860c28a89897abcebdda362a1c55b0b4528a99e0dd4371ca6c458ee00;
    bytes32 internal constant LOCK_TSLOT_V2 = 0xaee77e3860c28a89897abcebdda362a1c55b0b4528a99e0dd4371ca6c458eef0;

    uint256 internal constant RANGES_MAX = 48;
    uint256 internal constant BANDS_MAX = BANDS;
    uint256 internal constant MAX_WALK_STEPS = 24;

    struct LaunchV2 {

        address token;
        uint8 presetId;
        uint8 msClass;
        uint8 flags;
        uint8 nRanges;
        uint8 nBands;
        uint8 graduated;
        uint32 presetVersion;

        address quote;
        uint64 createdAt;

        address creator;
        uint64 createdBlock;

        bytes32 presetHash;

        uint64 creatorUnlockAt;
        uint16 phiBps;
        uint16 wcBps;
        uint16 psiTailBps;
        uint16 teamBuyShareBps;
        uint16 teamSlotMaxBps;
        uint16 platformMsBps;
        uint16 floorMsBps;
        uint32[5] feePpm;

        uint16[BANDS_MAX] bandWidthBps;
        uint16[BANDS_MAX] bandShareBps;

        uint128 sqrtP0;
        uint128 sqrtP;
        uint128 sqrtF;
        uint128 sqrtLMax;

        uint64 supply;
        uint64 deadTokens;
        uint128 f;
        uint128[BANDS_MAX] bandMoney;

        uint128[4] msBooked;
        uint128[4] msPaid;
        uint64 lastBlock;
        uint64 lastTs;

        uint128[48] rngSqrtA;
        uint128[48] rngSqrtB;
        uint64[48] rngTokens;


        uint64[48] rngAskLeft;
        uint64[48] rngBack;
        uint128[48] rngPlace;
        uint16[48] rngTheta;
        uint16[48] rngPsi;
        uint8[48] rngKind;
        uint8[48] rngClass;

        uint64 floorTokens;
        uint64[BANDS_MAX] bandTokens;
        uint128[BANDS_MAX + 1] bandEdge;


        uint8 nC;
        uint16 ckBps;
        uint64 ckFloorTokens;
        uint128 ckAtF;
        uint128[BANDS_MAX] bandF;
        uint128[BANDS_MAX] bandFClaim;

        uint64 incinerated;

        address data;

        uint32[48] rngMsCap;


        uint32[5] feeStartPpm;
        uint128 sqrtFeeA;
        uint128 sqrtFeeB;


        KPotV2 kpot;
    }



    struct KPotV2 {
        uint128 kAtF;
        uint64 kFloorTokens;
        bool on;


        uint32 kKept;
    }





    struct AgencyDealV1 {
        uint256 launchId;
        address launcher;
        uint8 n;
        bool isToken;
        uint8 released;
        uint8 end;
        uint16 feeBps;
        uint16 agencyBps;
        uint8 status;
        uint8 cancel;
        uint8 nKols;
        uint8 nRequired;
        uint16 requiredMask;
        address agency;
        int64 expiry;
        int64 lockedAt;
        address asset;
        bytes32 ref32;
        bytes32 requiredHash;
        uint256[8] targets;
        uint256[8] amounts;
        int64[8] armedAt;
        uint64[8] armedBlock;
        uint8[8] kinds;
        uint8[8] proof;
        int64[8] proofEnds;
        bytes32[8] proofHash;
        uint256 volAtLock;
        address[10] kols;
        uint16[10] kolBps;
    }

    struct Layout {
        mapping(uint256 => LaunchV2) launches;

        mapping(address => bool) holderSkip;

        bool holderFeeToIndex;

        mapping(uint256 => RewardsV2) rewards;


        mapping(address => uint256) held;

        uint256 launchCount;

        mapping(address => uint256) launchOfToken;

        mapping(uint256 => bytes) presetRow;
        mapping(uint256 => uint32) presetRowVersion;

        uint8 nextPresetId;

        mapping(uint256 => PresetMetaV2) presetMeta;

        mapping(bytes32 => uint256) launchOfPair;

        mapping(bytes32 => DealEscrowV2) dealEscrows;

        mapping(uint256 launchId => mapping(address referrer => uint256)) refVolume;


        mapping(bytes32 => AgencyDealV1) agencyDeals;
    }




    struct DealEscrowV2 {
        uint256 launchId;
        address launcher;
        uint8 n;
        bool isToken;
        uint8 released;
        bool refunded;
        uint16 feeBps;
        int64 expiry;
        address kol;
        address asset;
        bytes32 ref32;
        uint256[8] targets;
        uint256[8] amounts;
        int64[8] armedAt;
        uint64[8] armedBlock;
        uint8 cancel;

        uint8 version;
        uint16 agencyBps;
        address agency;
        uint8[8] kinds;
        uint8[8] proof;
        int64[8] proofEnds;
        bytes32[8] proofHash;
        uint256 volAtLock;
    }


    struct PresetMetaV2 {
        bool enabled;
        bool deleted;
        bytes32 rowHash;
    }



    struct RewardsV2 {
        uint128 creatorOwed;
        uint128 platformOwed;
        uint128 cutOwed;
        uint128 holderOwed;
        uint128 slotOwedTotal;
        uint64 teamShareBuyDay;
        uint128[10] slotOwed;
        uint32[10] slotWeightPpb;
        address[10] slotMember;
        address[3] creatorRef;
        uint128[3] creatorRefOwed;
        uint64[10] slotBoughtOwed;
        uint64 slotBoughtTotal;


        uint64 teamBuyOwed;
        uint16 slotRateBps;

        uint64[10] teamBuyPart;

        uint64[10] slotShare;
        uint64 slotShareTotal;

        bytes32[10] slotHandle;


        uint16[10] slotDealFeeBps;


        address[10] slotAgency;
        uint16[10] slotAgencyBps;
    }



    function pairId(uint256 id) internal view returns (bytes32) {
        return keccak256(abi.encode(address(this), id));
    }

    function layout() internal pure returns (Layout storage l) {
        assembly ("memory-safe") {
            l.slot := LAYOUT_SLOT_V2
        }
    }
}
