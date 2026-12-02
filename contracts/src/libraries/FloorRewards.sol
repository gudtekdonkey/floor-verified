// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.24;











library FloorRewards {


    uint256 internal constant BPS = 10_000;


    uint256 internal constant TRADER_REF_BPS_1 = 2_400;
    uint256 internal constant TRADER_REF_BPS_2 = 420;
    uint256 internal constant TRADER_REF_BPS_3 = 180;

    uint256 internal constant CREATOR_REF_BPS_1 = 800;
    uint256 internal constant CREATOR_REF_BPS_2 = 140;
    uint256 internal constant CREATOR_REF_BPS_3 = 60;


    uint256 internal constant TRADER_REF_OG_BPS_1 = 4_000;
    uint256 internal constant TRADER_REF_OG_BPS_2 = 700;
    uint256 internal constant TRADER_REF_OG_BPS_3 = 300;
    uint256 internal constant CREATOR_REF_OG_BPS_1 = 2_400;
    uint256 internal constant CREATOR_REF_OG_BPS_2 = 420;
    uint256 internal constant CREATOR_REF_OG_BPS_3 = 180;

    uint256 internal constant OG_WINDOW_SECS = 15_811_200;
    uint16 internal constant OG_MAX = 100;

    uint256 internal constant MAX_MEMBERS = 10;
    uint256 internal constant WEIGHT_ONE = 1_000_000_000;
    uint256 internal constant PPM = 1_000_000;

    uint16 internal constant TEAM_SLOT_HARD_MAX_BPS = 9_500;
    uint256 internal constant MAX_EXTRA_LEGS = 4;


    uint256 internal constant CLAIM_CREATOR = 1;
    uint256 internal constant CLAIM_CREATOR_REF = 2;
    uint256 internal constant CLAIM_TEAM_SLOT = 4;
    uint256 internal constant CLAIM_TRADER_REF = 8;

    uint256 internal constant RESERVED_HOLDER_BIT = 16;
    uint256 internal constant CLAIM_EXTRA = 32;

    uint256 internal constant CLAIM_PAYOUT = 64;
    uint256 internal constant CLAIM_ALL = 111;


    uint8 internal constant EMPTY = 0;
    uint8 internal constant REQUESTED = 1;
    uint8 internal constant MEMBER = 2;


    bytes32 internal constant STORE_SLOT = 0xedc53fde0f7f214d9d2d6d847548f53f38fc623e1b962cd4902a5c9c251b0d00;




    struct Owed {
        uint128 creator;
        uint128 creatorRef;
        uint128 teamSlot;
        uint128 traderRef;
        uint128 holder;
        uint128 extra;
    }


    struct Member {
        address key;
        uint8 state;
        bytes32 handle;
        uint128 paid;
        uint128 requested;
    }



    struct Slot {
        uint16 rateBps;
        uint32 boughtPpm;
        bool free;
        bool open;
        uint128 price;
        uint128 bought;
        uint128 reserved;
        uint32[10] weights;
        Member[10] members;
    }


    struct LaunchRewards {
        address creator;
        address quote;
        address[3] creatorRefs;
        address[4] extraDest;
    }

    struct Store {
        mapping(address wallet => mapping(address quote => Owed)) owed;

        mapping(address quote => uint256) owedTotal;

        mapping(address quote => uint256) bucket;

        mapping(address trader => address[3]) traderRefs;
        mapping(bytes32 launchId => LaunchRewards) launches;
        mapping(bytes32 launchId => Slot) slots;

        mapping(bytes32 handle => mapping(address quote => uint256)) handleOwed;
        mapping(bytes32 handle => address) handleWallet;

        address holderPayout;

        mapping(address quote => uint256) floorTokenAccrued;

        mapping(address wallet => mapping(address quote => uint256)) payoutOwed;


        mapping(address quote => uint256) holderBucket;



        mapping(bytes32 launchId => mapping(address wallet => TeamShareEntry)) teamShare;
        mapping(address wallet => mapping(address quote => uint64)) teamShareEpoch;

        mapping(bytes32 launchId => mapping(address wallet => uint256)) teamShareBought;
        mapping(bytes32 launchId => uint256) teamShareBoughtTotal;

        mapping(bytes32 launchId => uint64) teamShareDay;


        mapping(address referrer => OgWindow) og;

        uint16 ogCount;
        uint64 ogTotal;
    }


    struct OgWindow {
        uint64 from;
        uint64 until;
        bool revoked;
    }


    struct TeamShareEntry {
        uint128 amount;
        uint64 epoch;
    }




    event Claimed(
        address indexed wallet,
        address indexed sender,
        address indexed quote,
        uint16 types,
        uint256 creator,
        uint256 creatorRef,
        uint256 teamSlot,
        uint256 traderRef,
        uint256 holder,
        uint256 extra,
        uint256 amount
    );

    event ClaimSkipped(address indexed wallet, address indexed quote, uint256 amount);
    event TeamSlotOpened(uint256 indexed launchId, uint16 rateBps, uint256 price);
    event TeamSlotMember(
        uint256 indexed launchId,
        uint8 index,
        bytes32 key,
        uint8 kind,
        uint8 state,
        uint256 paid,
        uint256 requested,
        uint256 bought,
        uint32 boughtPpm
    );
    event HandleBound(bytes32 indexed handleId, address indexed wallet, uint256 moved);

    event PayoutOwed(address indexed wallet, address indexed quote, uint256 amount);
    event PayoutClaimed(address indexed wallet, address indexed sender, address indexed quote, address to, uint256 amount);



    error UnknownClaimType(uint256 types);
    error Overflow();
    error SlotRateOverMax();
    error SlotExists();
    error NoTeamSlot();
    error NotCreator();
    error TeamSlotFull();
    error BadMember();
    error NotRequested();
    error TeamSlotPaidMember();
    error HandleAlreadyBound();
    error ZeroAmount();



    function store() internal pure returns (Store storage s) {
        bytes32 slot = STORE_SLOT;

        assembly ("memory-safe") {
            s.slot := slot
        }
    }





    function part(uint256 leg, uint256 bps) internal pure returns (uint256) {
        return mulDiv(leg, bps, BPS);
    }



    function traderBps(Store storage rs, address[3] memory tr) internal view returns (uint256[3] memory bps, uint256 og) {
        bps = [TRADER_REF_BPS_1, TRADER_REF_BPS_2, TRADER_REF_BPS_3];
        uint256[3] memory hi = [TRADER_REF_OG_BPS_1, TRADER_REF_OG_BPS_2, TRADER_REF_OG_BPS_3];
        for (uint256 i; i < 3; ++i) {
            if (tr[i] != address(0) && block.timestamp < rs.og[tr[i]].until) (bps[i], og) = (hi[i], og | (1 << i));
        }
    }



    function creatorBps(Store storage rs, address[3] memory cr, uint256 createdAt)
        internal
        view
        returns (uint256[3] memory bps, uint256 og)
    {
        bps = [CREATOR_REF_BPS_1, CREATOR_REF_BPS_2, CREATOR_REF_BPS_3];
        uint256[3] memory hi = [CREATOR_REF_OG_BPS_1, CREATOR_REF_OG_BPS_2, CREATOR_REF_OG_BPS_3];
        for (uint256 i; i < 3; ++i) {
            if (cr[i] == address(0)) continue;
            OgWindow storage w = rs.og[cr[i]];
            (uint256 from, uint256 until) = (w.from, w.until);
            if (from != 0 && from <= createdAt && createdAt < until && block.timestamp < until) {
                (bps[i], og) = (hi[i], og | (1 << (i + 3)));
            }
        }
    }


    function slices(uint256 fee, bool[3] memory present, uint256[3] memory bps)
        internal
        pure
        returns (uint256[3] memory out, uint256 left)
    {
        left = fee;
        for (uint256 i; i < 3; ++i) {
            if (!present[i] || bps[i] == 0) continue;
            uint256 v = _min(part(fee, bps[i]), left);
            out[i] = v;
            left -= v;
        }
    }


    function weights(uint256[10] memory paid, uint256 bought) internal pure returns (uint32[10] memory w) {
        if (bought == 0) return w;

        uint256 total;
        for (uint256 i; i < MAX_MEMBERS; ++i) total += paid[i];
        if (total > bought) revert Overflow();
        for (uint256 i; i < MAX_MEMBERS; ++i) {
            w[i] = uint32(mulDiv(_min(paid[i], bought), WEIGHT_ONE, bought));
        }
    }



    function slotWeights(uint256[10] memory shares) internal pure returns (uint32[10] memory w) {
        uint256 total;
        for (uint256 i; i < MAX_MEMBERS; ++i) total += shares[i];
        if (total > type(uint128).max) revert Overflow();
        if (total == 0) {
            w[0] = uint32(WEIGHT_ONE);
            return w;
        }
        return weights(shares, total);
    }


    function splitMembers(uint256 amount, uint32[10] memory w) internal pure returns (uint256[10] memory parts, uint256 dust) {
        uint256 given;
        for (uint256 i; i < MAX_MEMBERS; ++i) {
            uint256 wi = w[i] > WEIGHT_ONE ? WEIGHT_ONE : w[i];
            if (wi == 0) continue;

            parts[i] = _min(mulDiv(amount, wi, WEIGHT_ONE), amount - given);
            given += parts[i];
        }
        dust = amount > given ? amount - given : 0;
    }




    function creditBucket(address quote, uint256 amount) internal {
        if (amount > 0) store().bucket[quote] += amount;
    }


    function debitHolderBucket(address quote, uint256 amount) internal {
        store().holderBucket[quote] -= amount;
    }


    function debitBucket(address quote, uint256 amount) internal {
        store().bucket[quote] -= amount;
    }









    function claim(address wallet, uint256 types, address[] calldata quotes)
        internal
        returns (uint256[] memory paid)
    {
        if (types & ~CLAIM_ALL != 0) revert UnknownClaimType(types);
        Store storage s = store();
        paid = new uint256[](quotes.length);
        for (uint256 i; i < quotes.length; ++i) {
            address q = quotes[i];
            Owed storage o = s.owed[wallet][q];
            uint256[6] memory c;
            if (types & CLAIM_CREATOR != 0) (c[0], o.creator) = (o.creator, 0);
            if (types & CLAIM_CREATOR_REF != 0) (c[1], o.creatorRef) = (o.creatorRef, 0);
            if (types & CLAIM_TEAM_SLOT != 0) (c[2], o.teamSlot) = (o.teamSlot, 0);
            if (types & CLAIM_TRADER_REF != 0) (c[3], o.traderRef) = (o.traderRef, 0);
            if (types & CLAIM_EXTRA != 0) (c[5], o.extra) = (o.extra, 0);
            if (types & CLAIM_PAYOUT != 0) paid[i] = claimPayout(wallet, q, wallet);
            uint256 amount = c[0] + c[1] + c[2] + c[3] + c[4] + c[5];
            if (amount == 0) continue;
            s.owedTotal[q] -= amount;
            if (_transfer(q, wallet, amount)) {
                paid[i] += amount;

                if (c[2] != 0) ++s.teamShareEpoch[wallet][q];
                emit Claimed(wallet, msg.sender, q, uint16(types), c[0], c[1], c[2], c[3], c[4], c[5], amount);
            } else {

                o.creator = _add128(o.creator, c[0]);
                o.creatorRef = _add128(o.creatorRef, c[1]);
                o.teamSlot = _add128(o.teamSlot, c[2]);
                o.traderRef = _add128(o.traderRef, c[3]);
                o.holder = _add128(o.holder, c[4]);
                o.extra = _add128(o.extra, c[5]);
                s.owedTotal[q] += amount;
                emit ClaimSkipped(wallet, q, amount);
            }
        }
    }


    function owePayout(address wallet, address quote, uint256 amount) internal {
        Store storage s = store();
        s.payoutOwed[wallet][quote] += amount;
        s.owedTotal[quote] += amount;
        emit PayoutOwed(wallet, quote, amount);
    }


    function claimPayout(address wallet, address quote, address to) internal returns (uint256 amount) {
        Store storage s = store();
        amount = s.payoutOwed[wallet][quote];
        if (amount == 0) return 0;
        s.payoutOwed[wallet][quote] = 0;
        s.owedTotal[quote] -= amount;
        if (_transfer(quote, to, amount)) {
            emit PayoutClaimed(wallet, msg.sender, quote, to, amount);
        } else {
            s.payoutOwed[wallet][quote] += amount;
            s.owedTotal[quote] += amount;
            emit ClaimSkipped(wallet, quote, amount);
            amount = 0;
        }
    }


    address internal constant NATIVE = address(0);



    function tryTransfer(address quote, address to, uint256 amount) internal returns (bool) {
        return _transfer(quote, to, amount);
    }

    function _transfer(address quote, address to, uint256 amount) private returns (bool ok) {
        if (quote == NATIVE) {

            assembly ("memory-safe") {
                ok := call(gas(), to, amount, 0, 0, 0, 0)
            }
            return ok;
        }
        if (quote.code.length == 0) return false;
        bytes memory data = abi.encodeWithSelector(0xa9059cbb, to, amount);

        assembly ("memory-safe") {
            mstore(0x00, 0)
            let success := call(gas(), quote, 0, add(data, 0x20), mload(data), 0x00, 0x20)
            let rs := returndatasize()
            ok := and(success, or(iszero(rs), and(gt(rs, 31), eq(mload(0x00), 1))))
        }
    }







    function bindHandle(bytes32 handle, address wallet, address[] calldata quotes) internal {
        Store storage s = store();
        if (wallet == address(0)) revert BadMember();
        if (s.handleWallet[handle] != address(0)) revert HandleAlreadyBound();
        s.handleWallet[handle] = wallet;
        emit HandleBound(handle, wallet, _moveHandleOwed(s, handle, wallet, quotes));
    }


    function moveHandleOwed(bytes32 handle, address[] calldata quotes) internal returns (address wallet, uint256 moved) {
        Store storage s = store();
        wallet = s.handleWallet[handle];
        if (wallet == address(0)) return (wallet, 0);
        moved = _moveHandleOwed(s, handle, wallet, quotes);
    }

    function _moveHandleOwed(Store storage s, bytes32 handle, address wallet, address[] calldata quotes)
        private
        returns (uint256 moved)
    {
        for (uint256 i; i < quotes.length; ++i) {
            uint256 v = s.handleOwed[handle][quotes[i]];
            if (v == 0) continue;
            moved += v;
            s.handleOwed[handle][quotes[i]] = 0;
            Owed storage o = s.owed[wallet][quotes[i]];
            o.teamSlot = _add128(o.teamSlot, v);
        }
    }





    function _min(uint256 a, uint256 b) private pure returns (uint256) {
        return a < b ? a : b;
    }

    function _u128(uint256 v) private pure returns (uint128) {
        if (v > type(uint128).max) revert Overflow();
        return uint128(v);
    }

    function _add128(uint128 a, uint256 b) private pure returns (uint128) {
        return _u128(uint256(a) + b);
    }


    function mulDiv(uint256 a, uint256 b, uint256 d) internal pure returns (uint256 result) {
        unchecked {
            uint256 prod0;
            uint256 prod1;
            assembly {
                let mm := mulmod(a, b, not(0))
                prod0 := mul(a, b)
                prod1 := sub(sub(mm, prod0), lt(mm, prod0))
            }
            if (prod1 == 0) {
                return prod0 / d;
            }
            if (d <= prod1) revert Overflow();
            uint256 remainder;
            assembly {
                remainder := mulmod(a, b, d)
                prod1 := sub(prod1, gt(remainder, prod0))
                prod0 := sub(prod0, remainder)
            }
            uint256 twos = d & (~d + 1);
            assembly {
                d := div(d, twos)
                prod0 := div(prod0, twos)
                twos := add(div(sub(0, twos), twos), 1)
            }
            prod0 |= prod1 * twos;
            uint256 inv = (3 * d) ^ 2;
            inv *= 2 - d * inv;
            inv *= 2 - d * inv;
            inv *= 2 - d * inv;
            inv *= 2 - d * inv;
            inv *= 2 - d * inv;
            inv *= 2 - d * inv;
            result = prod0 * inv;
        }
    }
}
