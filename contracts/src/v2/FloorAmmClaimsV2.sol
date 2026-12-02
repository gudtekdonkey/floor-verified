// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {SafeERC20} from "@openzeppelin/contracts/token/ERC20/utils/SafeERC20.sol";
import {IFloorAmm} from "../interfaces/IFloorAmm.sol";
import {FloorStorage} from "../FloorStorage.sol";
import {FloorRewards as Rw} from "../libraries/FloorRewards.sol";
import {FloorBookStorage as S} from "./storage/FloorBookStorage.sol";
import {FloorCreditV2 as Cr} from "./engines/FloorCreditV2.sol";
import {FloorSlotV2 as Sl} from "./FloorSlotV2.sol";
import {FloorSqrtV2 as Sq} from "./math/FloorSqrtV2.sol";
import {FloorDealFeeV2 as Df} from "./math/FloorDealFeeV2.sol";
import {FloorAmmDealEscrowV2} from "./FloorAmmDealEscrowV2.sol";
import {FloorDealEscrowV3 as D3} from "./math/FloorDealEscrowV3.sol";


interface IFloorTokenTake {
    function takeOwed(address wallet) external returns (uint256);
}


interface IFloorBurnV2 {
    function burn(uint256 amount) external;
    function circulatingOf(uint256 launchId) external view returns (uint256 sCirc, uint256 sBelow, uint256 dead);
}











contract FloorAmmClaimsV2 is FloorAmmDealEscrowV2 {
    using SafeERC20 for IERC20;

    uint256 internal constant CLAIM_CREATOR = 1;
    uint256 internal constant CLAIM_CREATOR_REF = 2;
    uint256 internal constant CLAIM_TEAM_SLOT = 4;
    uint256 internal constant CLAIM_TEAM_BUY = 128;
    uint256 internal constant CLAIM_SHARE_BOUGHT = 256;
    uint256 internal constant CLAIM_HOLDER = 512;

    uint256 internal constant CLAIM_KNOWN_V2 = (Rw.CLAIM_ALL & ~Rw.CLAIM_EXTRA) | CLAIM_TEAM_BUY | CLAIM_SHARE_BOUGHT | CLAIM_HOLDER;

    uint256 internal constant TOKEN_SCALE = 1e12;
    uint256 internal constant PLACES = 10;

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


    struct Quote {
        uint256 creator;
        uint256 creatorRef;
        uint256 teamSlot;
        uint256 holder;
    }






    function teamSlotAdd(uint256 launchId, bytes32 key, uint8 kind, uint256 amount, bool) external payable nonReentrant {
        if (msg.value != 0) revert IFloorAmm.BadValue();
        _add(launchId, key, kind, amount, 0, 0, address(0), 0);
    }




    function teamSlotAddDeal(uint256 launchId, bytes32 key, uint8 kind, uint256 amount, uint16 dealFeeBps)
        external
        nonReentrant
    {
        if (dealFeeBps > _s().dealFeeCapBps) revert IFloorAmm.DealFeeOverCap();
        uint256 i = _add(launchId, key, kind, amount, 1, dealFeeBps, address(0), 0);
        emit IFloorAmm.TeamSlotDealFee(launchId, uint8(i), key, dealFeeBps);
    }



    function teamSlotAddDealV3(uint256 launchId, bytes32 key, uint8 kind, uint256 amount, uint16 dealFeeBps, address agency, uint16 agencyBps)
        external
        nonReentrant
    {
        if (dealFeeBps > _s().dealFeeCapBps) revert IFloorAmm.DealFeeOverCap();
        if ((agency == address(0)) != (agencyBps == 0) || agencyBps > D3.AGENCY_BPS_MAX) revert IFloorAmm.DealEscrowAgency();
        uint256 i = _add(launchId, key, kind, amount, 2, dealFeeBps, agency, agencyBps);
        emit IFloorAmm.TeamSlotDealFee(launchId, uint8(i), key, dealFeeBps);
        if (agency != address(0)) emit IFloorAmm.TeamSlotAgency(launchId, uint8(i), key, agency, agencyBps);
    }


    function _add(uint256 launchId, bytes32 key, uint8 kind, uint256 amount, uint8 deal, uint16 bps, address agency, uint16 abps)
        internal
        returns (uint256 i)
    {
        S.LaunchV2 storage L = _v2(launchId);
        if (kind > 1) revert IFloorAmm.BadArgument();
        if (kind == 0 && uint256(key) >> 160 != 0) revert IFloorAmm.BadArgument();
        if (key == bytes32(0)) revert Rw.BadMember();
        if (amount == 0) revert IFloorAmm.NothingToDo();
        if (msg.sender != L.creator) revert IFloorAmm.NotCreator();
        S.RewardsV2 storage R = S.layout().rewards[launchId];
        address wallet = kind == 0 ? address(uint160(uint256(key))) : address(0);
        i = PLACES;
        uint256 free = PLACES;
        for (uint256 j; j < PLACES; ++j) {
            address m = _payee(L, R, j);

            if (kind == 0 ? m == wallet : R.slotHandle[j] == key) {
                i = j;
                break;
            }
            if (free == PLACES && m == address(0) && R.slotHandle[j] == bytes32(0)) free = j;
        }
        if (i == PLACES) {
            if (free == PLACES) revert IFloorAmm.TeamSlotFull();
            i = free;
            if (kind == 0) R.slotMember[i] = wallet;
            else R.slotHandle[i] = key;
            if (deal != 0) R.slotDealFeeBps[i] = bps;
            if (deal == 2) (R.slotAgency[i], R.slotAgencyBps[i]) = (agency, abps);
        } else if (
            deal != 0 && (R.slotDealFeeBps[i] != bps || (deal == 2 && (R.slotAgency[i] != agency || R.slotAgencyBps[i] != abps)))
        ) {
            revert IFloorAmm.DealFeeFixed();
        }
        uint256 share = uint256(R.slotShare[i]) + amount;
        uint256 total = uint256(R.slotShareTotal) + amount;
        if (total > type(uint64).max) revert IFloorAmm.Overflow();
        R.slotShare[i] = uint64(share);
        R.slotShareTotal = uint64(total);
        uint256[10] memory shares;
        for (uint256 j; j < PLACES; ++j) {
            shares[j] = R.slotShare[j];
        }
        R.slotWeightPpb = Rw.slotWeights(shares);
        emit IFloorAmm.TeamSlotMember(launchId, uint8(i), key, kind, Rw.MEMBER, share, 0, total, 1e6);
    }




    function unlockCreatorBuy(uint256 launchId) external nonReentrant returns (uint256 tokens) {
        S.LaunchV2 storage L = _v2(launchId);
        S.RewardsV2 storage R = S.layout().rewards[launchId];
        bool due = block.timestamp >= L.creatorUnlockAt;
        bool split = R.teamBuyOwed != 0 && due;
        _split(launchId, L, R, L.creator);
        uint256 b = due ? R.teamBuyPart[0] : 0;
        if (b == 0) {
            if (!split) {
                if (R.teamBuyOwed != 0) revert IFloorAmm.Locked();
                revert IFloorAmm.NothingToUnlock();
            }
            return 0;
        }
        R.teamBuyPart[0] = 0;
        tokens = b * TOKEN_SCALE;
        S.layout().held[L.token] -= tokens;
        IERC20(L.token).safeTransfer(L.creator, tokens);
        _covers(L.token);

        emit IFloorAmm.TeamBuyClaimed(launchId, L.creator, 0, tokens);
    }

    function _v2(uint256 id) internal view returns (S.LaunchV2 storage L) {
        L = S.layout().launches[id];
        if (L.token == address(0)) revert IFloorAmm.UnknownLaunch();
    }







    event TokensBurnedV2(
        uint256 indexed launchId,
        address indexed wallet,
        uint8 role,
        uint8 place,
        uint256 fromTeamBuy,
        uint256 fromWallet,
        uint256 balanceBefore,
        uint256 owedAfter,
        uint256[10] split,
        uint256 supply,
        uint256 sOut,
        uint256 floorAfterX64,
        uint256 fromShareBought
    );

    function burnTeamV2(uint256 launchId, uint8 place, uint256 amount) external nonReentrant {
        if (amount == 0) revert IFloorAmm.NothingToDo();
        if (amount % TOKEN_SCALE != 0 || place >= PLACES) revert IFloorAmm.BadArgument();
        S.LaunchV2 storage L = _v2(launchId);
        S.RewardsV2 storage R = S.layout().rewards[launchId];
        address w = msg.sender;
        if (_payee(L, R, place) != w) revert IFloorAmm.RoleNotHeld();

        uint256[10] memory split = _split(launchId, L, R, address(0));
        uint256 units = amount / TOKEN_SCALE;
        uint256 tb = R.teamBuyPart[place];
        uint256 sb = R.slotBoughtOwed[place];
        if (units > tb + sb) revert IFloorAmm.BurnTooLarge();
        uint256 balanceBefore = _teamHeld(L, R, w) * TOKEN_SCALE + IERC20(L.token).balanceOf(w);
        uint256 fromTb = units < tb ? units : tb;
        uint256 fromSb = units - fromTb;
        R.teamBuyPart[place] = uint64(tb - fromTb);
        if (fromSb != 0) {
            R.slotBoughtOwed[place] = uint64(sb - fromSb);
            R.slotBoughtTotal -= uint64(fromSb);
        }
        S.layout().held[L.token] -= amount;
        IFloorBurnV2(L.token).burn(amount);
        _covers(L.token);
        _burned(launchId, L, w, place, fromTb, balanceBefore, (tb + sb - units), split, fromSb);
    }



    function _teamHeld(S.LaunchV2 storage L, S.RewardsV2 storage R, address w) internal view returns (uint256 t) {
        for (uint256 i; i < PLACES; ++i) {
            if (_payee(L, R, i) == w) t += uint256(R.teamBuyPart[i]) + R.slotBoughtOwed[i];
        }
        if (w == L.creator) t += R.teamBuyOwed;
    }

    function _burned(
        uint256 id,
        S.LaunchV2 storage L,
        address w,
        uint8 place,
        uint256 fromTb,
        uint256 before,
        uint256 owedAfter,
        uint256[10] memory split,
        uint256 fromSb
    ) internal {
        uint8 role;
        if (w == L.creator) {
            role = 1;
        } else {
            S.RewardsV2 storage R = S.layout().rewards[id];
            for (uint256 i = 1; i < PLACES; ++i) {
                if (Sl.member(R, i) == w) role = 2;
            }
        }
        (uint256 sOut,,) = IFloorBurnV2(address(this)).circulatingOf(id);
        emit TokensBurnedV2(
            id,
            w,
            role,
            place,
            fromTb * TOKEN_SCALE,
            0,
            before,
            owedAfter * TOKEN_SCALE,
            split,
            uint256(L.supply) * TOKEN_SCALE,
            sOut * TOKEN_SCALE,
            Sq.priceX64(L.sqrtF),
            fromSb * TOKEN_SCALE
        );
    }



    function claim(address wallet, uint256 types, uint256[] calldata launchIds, address[] calldata quotes_)
        external
        nonReentrant
        returns (uint256[] memory paid)
    {
        if (types & ~CLAIM_KNOWN_V2 != 0) revert IFloorAmm.UnknownClaimType();

        if (types == 0) revert IFloorAmm.NothingToDo();
        S.Layout storage v = S.layout();
        if (wallet != address(0)) {
            for (uint256 i; i < launchIds.length; ++i) {
                uint256 id = launchIds[i];
                S.LaunchV2 storage L = v.launches[id];

                if (L.token == address(0)) continue;

                uint256 t = types & CLAIM_HOLDER != 0 && !_listed(L.quote, quotes_) ? types & ~CLAIM_HOLDER : types;
                uint256 got = _quoteSide(id, L, v.rewards[id], wallet, t);
                if (types & (CLAIM_TEAM_BUY | CLAIM_SHARE_BOUGHT) != 0) _tokenSide(id, L, v.rewards[id], wallet, types);
                if (got != 0) _covers(L.quote);
            }
        }
        paid = Rw.claim(wallet, types & Rw.CLAIM_ALL, quotes_);
        for (uint256 i; i < quotes_.length; ++i) {
            if (paid[i] != 0) _covers(quotes_[i]);
        }
    }

    function _listed(address q, address[] calldata quotes_) internal pure returns (bool) {
        for (uint256 j; j < quotes_.length; ++j) {
            if (quotes_[j] == q) return true;
        }
        return false;
    }


    function _quoteSide(uint256 id, S.LaunchV2 storage L, S.RewardsV2 storage R, address wallet, uint256 types)
        internal
        returns (uint256 amount)
    {
        Quote memory t;

        uint256[PLACES] memory dOwed;
        uint256[PLACES] memory dFee;
        uint256[PLACES] memory aPart;
        if (types & CLAIM_CREATOR != 0 && L.creator == wallet) {
            (t.creator, R.creatorOwed) = (R.creatorOwed, 0);
        }
        if (types & CLAIM_CREATOR_REF != 0) {
            for (uint256 i; i < 3; ++i) {
                if (R.creatorRef[i] == wallet) {
                    t.creatorRef += R.creatorRefOwed[i];
                    R.creatorRefOwed[i] = 0;
                }
            }
        }
        if (types & CLAIM_TEAM_SLOT != 0) {
            for (uint256 i; i < PLACES; ++i) {
                if (Sl.member(R, i) != wallet) continue;
                uint128 c = R.slotOwed[i];
                if (c == 0) continue;
                R.slotOwed[i] = 0;
                if (c > R.slotOwedTotal) revert IFloorAmm.ClaimsShort();
                R.slotOwedTotal -= c;


                uint16 bps = R.slotDealFeeBps[i];
                uint16 abps = R.slotAgencyBps[i];
                if (bps != 0 || abps != 0) {
                    (, uint256 fee,) = Df.dealFee(c, bps);
                    R.platformOwed += uint128(fee);
                    (dOwed[i], dFee[i]) = (c, fee);
                    c -= uint128(fee);
                }

                if (abps != 0) {
                    (, uint256 ap,) = Df.dealFee(c, abps);
                    aPart[i] = ap;
                    c -= uint128(ap);
                }
                t.teamSlot += c;
            }
        }
        if (types & CLAIM_HOLDER != 0) {

            uint256 h = IFloorTokenTake(L.token).takeOwed(wallet);
            if (h > R.holderOwed) revert IFloorAmm.ClaimsShort();
            R.holderOwed -= uint128(h);
            t.holder = h;
        }
        amount = t.creator + t.creatorRef + t.teamSlot + t.holder;
        if (amount == 0) return 0;
        address q = L.quote;
        S.layout().held[q] -= amount;
        if (Rw.tryTransfer(q, wallet, amount)) {
            emit IFloorAmm.Claimed(wallet, msg.sender, q, uint16(types), t.creator, t.creatorRef, t.teamSlot, 0, t.holder, 0, amount);
        } else {

            Rw.owePayout(wallet, q, amount);
            emit IFloorAmm.ClaimSkipped(wallet, q, amount);
        }
        for (uint256 i; i < PLACES; ++i) {
            if (dOwed[i] != 0) emit IFloorAmm.DealFeePaid(id, uint8(i), wallet, dOwed[i], dFee[i]);
            if (aPart[i] != 0) _agencyPay(id, q, R.slotAgency[i], uint8(i), wallet, aPart[i]);
        }
    }


    function _agencyPay(uint256 id, address q, address agency, uint8 place, address member, uint256 ap) internal {
        S.layout().held[q] -= ap;
        if (!Rw.tryTransfer(q, agency, ap)) Rw.owePayout(agency, q, ap);
        emit IFloorAmm.TeamSlotAgencyPaid(id, place, member, agency, ap);
    }


    function _tokenSide(uint256 id, S.LaunchV2 storage L, S.RewardsV2 storage R, address wallet, uint256 types) internal {
        bool buy = types & CLAIM_TEAM_BUY != 0;
        if (buy) _split(id, L, R, wallet);
        bool due = block.timestamp >= L.creatorUnlockAt;
        uint256 tokens;
        for (uint256 i; i < PLACES; ++i) {
            if (_payee(L, R, i) != wallet) continue;
            if (buy && due) {
                uint256 b = R.teamBuyPart[i];
                if (b != 0) {
                    R.teamBuyPart[i] = 0;
                    tokens += b;
                    emit IFloorAmm.TeamBuyClaimed(id, wallet, uint8(i), b * TOKEN_SCALE);
                }
            }
            if (types & CLAIM_SHARE_BOUGHT != 0) {
                uint64 s = R.slotBoughtOwed[i];
                if (s != 0) {
                    R.slotBoughtOwed[i] = 0;
                    R.slotBoughtTotal -= s;
                    tokens += s;
                    emit IFloorAmm.TeamShareBoughtClaimed(id, wallet, uint256(s) * TOKEN_SCALE);
                }
            }
        }
        if (tokens == 0) return;
        uint256 chain = tokens * TOKEN_SCALE;
        S.layout().held[L.token] -= chain;
        IERC20(L.token).safeTransfer(wallet, chain);
        _covers(L.token);
    }



    function _split(uint256 id, S.LaunchV2 storage L, S.RewardsV2 storage R, address wallet)
        internal
        returns (uint256[10] memory chain)
    {
        uint256 buy = R.teamBuyOwed;
        if (buy == 0 || block.timestamp < L.creatorUnlockAt) return chain;
        R.teamBuyOwed = 0;
        uint32[10] memory w = R.slotWeightPpb;
        uint256 sum;
        for (uint256 i; i < PLACES; ++i) {
            sum += w[i];
        }
        uint256[10] memory parts;
        if (sum == 0) {
            parts[0] = buy;
        } else {
            uint256 dust;
            (parts, dust) = Rw.splitMembers(buy, w);
            parts[0] += dust;
        }
        for (uint256 i; i < PLACES; ++i) {
            R.teamBuyPart[i] += uint64(parts[i]);
            chain[i] = parts[i] * TOKEN_SCALE;
        }
        uint256 paid0 = wallet != address(0) && _payee(L, R, 0) == wallet ? chain[0] : 0;
        emit IFloorAmm.CreatorBuyUnlocked(id, L.creator, buy * TOKEN_SCALE, chain, paid0);
    }


    function _payee(S.LaunchV2 storage L, S.RewardsV2 storage R, uint256 i) internal view returns (address) {
        return i == 0 ? L.creator : Sl.member(R, i);
    }


    function _covers(address x) internal view {
        uint256 bal = x == NATIVE_QUOTE ? address(this).balance : IERC20(x).balanceOf(address(this));
        if (bal < Cr.heldIn(x)) revert IFloorAmm.ClaimsShort();
    }
}
