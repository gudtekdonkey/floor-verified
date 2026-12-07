// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;





library FloorBookTypes {

    struct BookRange {
        uint128 sqrtA;
        uint128 sqrtB;
        uint64 tokens;
        uint64 askLeft;
        uint64 back;
        uint128 place;
        uint16 thetaBps;
        uint16 psiBps;
        uint8 kind;
        uint8 class_;
    }


    struct LaunchBook {
        uint128 sqrtP;
        uint128 sqrtF;
        uint128 f;
        uint128[] bandMoney;
        uint8 nRanges;
        BookRange[48] ranges;
        uint128 sqrtLMax;
        uint64 floorTokens;
        uint64[] bandTokens;
        uint128[] bandEdge;
        uint8 nBands;
        uint8 nC;
        uint128[] bandF;
        uint128[] bandFClaim;
        uint128 ckAtF;
        uint64 ckFloorTokens;
        bool graduated;
        uint32[5] feePpm;

        uint128 kAtF;
        uint64 kFloorTokens;
        bool kpot;

        uint32 kKept;
    }


    struct LaunchMs {
        uint128[4] booked;
        uint128[4] paid;
    }


    struct HolderPos {
        bool matured;
        uint64 amount;
        uint64 avgTs;
        uint128 owed;
        uint128 indexSnap;
        bool skipped;
    }




    struct FeeCurve {
        uint32[5] feeStartPpm;
        uint128 sqrtFeeA;
        uint128 sqrtFeeB;
    }




    struct TeamSlot {
        uint64[10] teamBuyPart;
        uint32[10] slotWeightPpb;
        uint64[10] slotShare;
        address[10] slotMember;
        bytes32[10] slotHandle;
        uint128[10] slotOwed;
        uint64[10] slotBoughtOwed;
        address[10] wallet;
    }


    struct HolderBookV {
        uint128 index;
        uint64 wMatured;
        uint64 wPending;
        uint128 carry;
        uint128 dust;
    }
}


interface IFloorBookEvents {

    event Trade(
        uint256 indexed launchId,
        address indexed trader,
        address indexed recipient,
        bool isBuy,
        uint256 quoteGross,
        uint256 quoteNet,
        uint256 refund,
        uint256 tokens,
        uint256[5] fees,
        uint256 traderRef,
        uint256 fromResale,
        uint256 fromFirst,
        uint256 unfilled,
        uint128 sqrtBefore,
        uint128 sqrtAfter,
        uint128 sqrtF,
        uint256 floor,
        uint256 cushion,
        uint256 sCirc,
        uint8 steps,
        bool budgetHit,
        uint64 slot,
        uint64 ts,
        uint8 kind,
        uint256 creatorRef,
        uint256 bidMoney,
        uint256[4] msPaid
    );

    event HolderIndexRolled(uint256 indexed launchId, uint128 index, uint64 wMatured, uint64 wPending, uint128 carry);
    event DeadSynced(uint256 indexed launchId, uint256 added, uint256 deadTokens, uint256 sCirc);


    event HolderMoved(
        uint256 indexed launchId,
        address indexed from,
        address indexed to,
        uint256 value,
        uint256 fromBalance,
        uint256 toBalance
    );


    event BackingCredited(uint256 indexed launchId, address indexed donor, uint256 amount, uint256 fAfter, uint64 slot);





    event RefSlices(
        uint256 indexed launchId,
        address indexed trader,
        uint256[3] traderParts,
        uint256[3] creatorParts,
        uint8 og,
        address refWallet
    );

    event OgUserSet(address indexed referrer, uint64 from, uint64 until, uint16 count);

    event OgUserRevoked(address indexed referrer, uint64 until, uint16 count);


    event BookRelayed(uint256 indexed launchId, bool ok);
    error RowTooManyRanges();
    error RowNotFeasible();
    error NotToken();

    error OgFull();

    error OgAlreadySet();
}
