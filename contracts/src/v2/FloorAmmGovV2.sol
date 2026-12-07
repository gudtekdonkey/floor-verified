// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.26;

import {Initializable} from "@openzeppelin/contracts-upgradeable/proxy/utils/Initializable.sol";
import {IERC20Metadata} from "@openzeppelin/contracts/token/ERC20/extensions/IERC20Metadata.sol";
import {ECDSA} from "@openzeppelin/contracts/utils/cryptography/ECDSA.sol";
import {SignatureChecker} from "@openzeppelin/contracts/utils/cryptography/SignatureChecker.sol";
import {MessageHashUtils} from "@openzeppelin/contracts/utils/cryptography/MessageHashUtils.sol";
import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {IFloorAmm} from "../interfaces/IFloorAmm.sol";
import {IRegistries} from "../interfaces/IRegistries.sol";
import {FloorStorage} from "../FloorStorage.sol";
import {FloorRewards} from "../libraries/FloorRewards.sol";
import {FloorQuoteAlias} from "./FloorQuoteAlias.sol";
import {IFloorBookEvents} from "./FloorBookTypes.sol";
import {FloorAmmBurnV2} from "./FloorAmmBurnV2.sol";






contract FloorAmmGovV2 is FloorStorage, Initializable, FloorAmmBurnV2 {

    uint256 internal constant METADATA_BASE_MAX = 72;

    constructor() {
        _disableInitializers();
    }




    function initialize(address authority_, address timelock_, address referralAuthority_, address holderDest_)
        external
        initializer
    {
        if (authority_ == address(0)) revert IFloorAmm.BadArgument();
        Layout storage s = _s();
        s.authority = authority_;
        s.timelock = timelock_;
        s.referralAuthority = referralAuthority_;
        s.version = 1;
        FloorRewards.store().holderPayout = holderDest_;
        s.dealFeeCapBps = 1_000;
        _config();
    }

    function _config() internal {
        Layout storage s = _s();
        emit IFloorAmm.ConfigWritten(
            s.authority, s.pendingAuthority, s.timelock, s.referralAuthority, s.createPaused, FloorRewards.store().holderPayout
        );
    }

    function transferAuthority(address next) external onlyAuthority {
        _s().pendingAuthority = next;
        _config();
    }

    function acceptAuthority() external {
        Layout storage s = _s();
        if (msg.sender != s.pendingAuthority || msg.sender == address(0)) revert IFloorAmm.NotAuthority();
        s.authority = msg.sender;
        s.pendingAuthority = address(0);
        _config();
    }


    function setTimelock(address next) external {
        Layout storage s = _s();
        address t = s.timelock;
        if (t == address(0) ? msg.sender != s.authority : msg.sender != t) revert IFloorAmm.NotTimelock();
        s.timelock = next;
        _config();
    }


    function setCreatePaused(bool paused) external onlyAuthority {
        _s().createPaused = paused;
        _config();
    }

    function setReferralAuthority(address r) external onlyAuthority {
        _s().referralAuthority = r;
        _config();
    }



    function setDealFeeCap(uint16 capBps) external onlyAuthority {
        if (capBps > 5_000) revert IFloorAmm.DealFeeOverCap();
        _s().dealFeeCapBps = capBps;
        emit IFloorAmm.DealFeeCapSet(capBps);
    }

    function dealFeeCapBps() external view returns (uint16) {
        return _s().dealFeeCapBps;
    }

    function setHolderDest(address d) external onlyAuthority {
        FloorRewards.store().holderPayout = d;
        _config();
    }


    function setTreasury(address next) external {
        Layout storage s = _s();
        address t = s.timelock;
        if (t == address(0) || msg.sender != t) revert IFloorAmm.NotTimelock();
        if (next == address(0)) revert IFloorAmm.BadArgument();
        emit IFloorAmm.TreasurySet(s.treasury, next);
        s.treasury = next;
    }




    function addQuote(address token, uint256 createFee, uint256 usdCentsX64) external onlyAuthority {
        Layout storage s = _s();
        IRegistries.QuoteEntry storage Q = s.quotes[token];
        if (Q.listed) revert IFloorAmm.QuoteListed();
        if (FloorQuoteAlias.refused(token)) revert IFloorAmm.BadArgument();
        if (usdCentsX64 == 0 || usdCentsX64 > type(uint128).max) revert IFloorAmm.BadArgument();
        uint8 dec = token == NATIVE_QUOTE ? 18 : _decimalsOf(token);
        Q.listed = true;
        Q.enabled = true;
        Q.decimals = dec;
        Q.createFee = createFee;
        Q.usdCentsX64 = usdCentsX64;
        Q.updatedAt = uint64(block.timestamp);
        s.quoteList.push(token);
        emit IRegistries.QuoteWritten(token, true, createFee, usdCentsX64);
    }


    function updateQuote(address token, bool enabled, uint256 createFee, uint256 usdCentsX64) external onlyAuthority {
        IRegistries.QuoteEntry storage Q = _s().quotes[token];
        if (!Q.listed) revert IFloorAmm.QuoteNotListed();
        if (usdCentsX64 == 0 || usdCentsX64 > type(uint128).max) revert IFloorAmm.BadArgument();
        Q.enabled = enabled;
        Q.createFee = createFee;
        Q.usdCentsX64 = usdCentsX64;
        Q.updatedAt = uint64(block.timestamp);
        emit IRegistries.QuoteWritten(token, enabled, createFee, usdCentsX64);
    }


    function setPriceUpdater(address updater) external onlyAuthority {
        Layout storage s = _s();
        emit IRegistries.PriceUpdaterSet(s.priceUpdater, updater);
        s.priceUpdater = updater;
    }


    function setQuotePrice(address token, uint256 usdCentsX64) external {
        Layout storage s = _s();
        if (msg.sender != s.priceUpdater) revert IFloorAmm.NotPriceUpdater();
        IRegistries.QuoteEntry storage Q = s.quotes[token];
        if (!Q.listed) revert IFloorAmm.QuoteNotListed();
        if (usdCentsX64 == 0 || usdCentsX64 > type(uint128).max) revert IFloorAmm.BadArgument();
        Q.usdCentsX64 = usdCentsX64;
        Q.updatedAt = uint64(block.timestamp);
        emit IRegistries.QuoteWritten(token, Q.enabled, Q.createFee, usdCentsX64);
    }


    function _decimalsOf(address token) internal view returns (uint8 dec) {
        if (token.code.length == 0) revert IFloorAmm.BadArgument();
        try IERC20Metadata(token).decimals() returns (uint8 d) {
            dec = d;
        } catch {
            revert IFloorAmm.BadArgument();
        }
        if (dec > 30) revert IFloorAmm.BadArgument();
    }


    function setNativeCreateFee(uint256 fee) external onlyAuthority {
        _s().nativeCreateFee = fee;
        emit IFloorAmm.NativeCreateFeeSet(fee);
    }


    function setQuoteCap(address token, uint128 cap) external onlyAuthority {
        _s().risk[token].cap = cap;
        emit IFloorAmm.QuoteCapSet(token, cap);
    }





    function setMetadataBase(string calldata base) external onlyAuthority {
        bytes calldata b = bytes(base);
        uint256 n = b.length;
        if (n != 0) {
            bytes32 w;
            assembly ("memory-safe") {
                w := calldataload(b.offset)
            }
            bool ok = n <= METADATA_BASE_MAX && b[n - 1] != "/"
                && ((n > 8 && bytes8(w) == "https://") || (n > 7 && bytes7(w) == "ipfs://") || (n > 5 && bytes5(w) == "ar://"));
            for (uint256 i; ok && i < n; ++i) {
                ok = b[i] > 0x20 && b[i] < 0x7f;
            }
            if (!ok) revert IFloorAmm.MetadataBaseInvalid();
        }

        bytes memory padded = new bytes(96);
        for (uint256 i; i < n; ++i) {
            padded[i] = b[i];
        }
        Layout storage s = _s();
        s.metadataBase = abi.decode(padded, (bytes32[3]));
        s.metadataBaseLen = uint8(n);
        emit IFloorAmm.MetadataBaseSet(base);
    }

    function metadataBase() external view returns (string memory) {
        Layout storage s = _s();
        bytes memory all = abi.encodePacked(s.metadataBase);
        uint256 n = s.metadataBaseLen;
        assembly ("memory-safe") {
            mstore(all, n)
        }
        return string(all);
    }





    function _authorized(bytes32 h, uint256 deadline, bytes calldata authSig) internal view {
        if (block.timestamp > deadline) revert IFloorAmm.ReferralSigExpired();
        (address signer, ECDSA.RecoverError e,) = ECDSA.tryRecover(MessageHashUtils.toEthSignedMessageHash(h), authSig);
        if (e != ECDSA.RecoverError.NoError || signer != _s().referralAuthority) revert IFloorAmm.BadReferralSig();
    }


    function _consented(address who, bytes32 h, bytes calldata sig) internal view {
        if (msg.sender == who) return;
        if (!SignatureChecker.isValidSignatureNow(who, MessageHashUtils.toEthSignedMessageHash(h), sig)) {
            revert IFloorAmm.BadSignature();
        }
    }



    function setTraderRef(
        address trader,
        address[3] calldata tiers,
        uint256 deadline,
        bytes calldata authSig,
        bytes calldata traderSig
    ) external {
        bytes32 h = keccak256(abi.encode("floor.amm.traderRef.auth.v1", block.chainid, address(this), trader, tiers, deadline));
        _authorized(h, deadline, authSig);

        mapping(bytes32 => bool) storage used = _refAuthUsed();
        if (used[h]) revert IFloorAmm.BadReferralSig();
        used[h] = true;
        if (trader == address(0) || tiers[0] == address(0)) revert IFloorAmm.BadArgument();

        if (tiers[1] == address(0) && tiers[2] != address(0)) revert IFloorAmm.BadArgument();
        for (uint256 i; i < 3; ++i) {
            if (tiers[i] == trader) revert IFloorAmm.BadArgument();
        }
        FloorRewards.Store storage r = FloorRewards.store();
        if (r.traderRefs[trader][0] != address(0)) revert IFloorAmm.TraderRefSet();
        _consented(
            trader, keccak256(abi.encode("floor.amm.traderRef.v1", block.chainid, address(this), trader, tiers)), traderSig
        );
        r.traderRefs[trader] = tiers;
        emit IFloorAmm.TraderRefOpened(trader, tiers);
    }


    function _refAuthUsed() private pure returns (mapping(bytes32 => bool) storage m) {
        bytes32 slot = keccak256("floor.amm.v2.traderRef.authUsed");
        assembly ("memory-safe") {
            m.slot := slot
        }
    }



    function clearTraderRef(address trader) external onlyAuthority {
        FloorRewards.Store storage r = FloorRewards.store();
        if (r.traderRefs[trader][0] == address(0)) revert IFloorAmm.NothingToDo();
        delete r.traderRefs[trader];
        emit IFloorAmm.TraderRefCleared(trader);
    }






    function setOgUser(address referrer, uint256 deadline, bytes calldata authSig) external {
        _authorized(keccak256(abi.encode("floor.amm.ogUser.auth.v1", block.chainid, address(this), referrer, deadline)), deadline, authSig);
        if (referrer == address(0)) revert IFloorAmm.BadArgument();
        FloorRewards.Store storage r = FloorRewards.store();
        FloorRewards.OgWindow storage w = r.og[referrer];
        if (w.from != 0) revert IFloorBookEvents.OgAlreadySet();
        uint16 c = r.ogCount;
        if (c >= FloorRewards.OG_MAX) revert IFloorBookEvents.OgFull();
        (r.ogCount, r.ogTotal) = (c + 1, r.ogTotal + 1);
        uint64 from = uint64(block.timestamp);
        uint64 until = uint64(block.timestamp + FloorRewards.OG_WINDOW_SECS);
        (w.from, w.until) = (from, until);
        emit IFloorBookEvents.OgUserSet(referrer, from, until, c + 1);
    }



    function revokeOgUser(address referrer) external onlyAuthority {
        FloorRewards.Store storage r = FloorRewards.store();
        FloorRewards.OgWindow storage w = r.og[referrer];
        if (w.from == 0 || w.revoked) revert IFloorAmm.NothingToDo();
        uint64 until = w.until < block.timestamp ? w.until : uint64(block.timestamp);
        (w.until, w.revoked) = (until, true);
        uint16 c = r.ogCount - 1;
        r.ogCount = c;
        emit IFloorBookEvents.OgUserRevoked(referrer, until, c);
    }


    function ogUserOf(address referrer) external view returns (uint64 from, uint64 until, bool revoked) {
        FloorRewards.OgWindow storage w = FloorRewards.store().og[referrer];
        return (w.from, w.until, w.revoked);
    }

    function ogCount() external view returns (uint16 count, uint64 total) {
        FloorRewards.Store storage r = FloorRewards.store();
        return (r.ogCount, r.ogTotal);
    }



    function bindHandle(
        bytes32 handleId,
        address wallet,
        address[] calldata quotes_,
        uint256 deadline,
        bytes calldata authSig,
        bytes calldata walletSig
    ) external nonReentrant {
        _authorized(
            keccak256(
                abi.encode(
                    "floor.amm.bindHandle.auth.v1", block.chainid, address(this), handleId, wallet, quotes_, deadline
                )
            ),
            deadline,
            authSig
        );
        _consented(
            wallet, keccak256(abi.encode("floor.amm.bindHandle.v1", block.chainid, address(this), handleId, wallet)), walletSig
        );
        FloorRewards.bindHandle(handleId, wallet, quotes_);
    }


    function moveHandleOwed(bytes32 handleId, address[] calldata quotes_) external returns (uint256 moved) {
        address wallet;
        (wallet, moved) = FloorRewards.moveHandleOwed(handleId, quotes_);
        if (wallet == address(0)) revert IFloorAmm.NothingToDo();
        if (moved > 0) emit IFloorAmm.HandleOwedMoved(handleId, wallet, moved);
    }



    function claimPayoutTo(address quote, address to) external nonReentrant returns (uint256) {
        if (to == address(0)) revert IFloorAmm.BadArgument();
        uint256 paid = FloorRewards.claimPayout(msg.sender, quote, to);
        if (paid != 0) {
            uint256 held = quote == NATIVE_QUOTE ? address(this).balance : IERC20(quote).balanceOf(address(this));
            if (held < _owedIn(quote)) revert IFloorAmm.ClaimsShort();
        }
        return paid;
    }



    function NATIVE() external pure returns (address) {
        return NATIVE_QUOTE;
    }

    function authority() external view returns (address) {
        return _s().authority;
    }

    function pendingAuthority() external view returns (address) {
        return _s().pendingAuthority;
    }

    function timelock() external view returns (address) {
        return _s().timelock;
    }

    function treasury() external view returns (address) {
        return _s().treasury;
    }


    function priceUpdater() external view returns (address) {
        return _s().priceUpdater;
    }

    function referralAuthority() external view returns (address) {
        return _s().referralAuthority;
    }

    function holderDest() external view returns (address) {
        return FloorRewards.store().holderPayout;
    }

    function createPaused() external view returns (bool) {
        return _s().createPaused;
    }


    function nativeCreateFee() external view returns (uint256) {
        return _s().nativeCreateFee;
    }

    function quoteEntry(address token) external view returns (IRegistries.QuoteEntry memory) {
        return _s().quotes[token];
    }

    function quotes() external view returns (address[] memory) {
        return _s().quoteList;
    }



    function quoteRisk(address token) external view returns (uint256 accounted_, uint256 held, QuoteRisk memory risk_) {
        accounted_ = _owedIn(token);
        held = token == NATIVE_QUOTE ? address(this).balance : IERC20(token).balanceOf(address(this));
        risk_ = _s().risk[token];
    }



    function accounted(address quote) external view returns (uint256) {
        return _owedIn(quote);
    }


    function payoutOwed(address wallet, address quote) external view returns (uint256) {
        return FloorRewards.store().payoutOwed[wallet][quote];
    }

    function owedOf(address wallet, address quote) public view returns (IFloorAmm.Owed memory) {
        FloorRewards.Owed storage o = FloorRewards.store().owed[wallet][quote];
        return IFloorAmm.Owed(o.creator, o.creatorRef, o.teamSlot, o.traderRef, o.holder, o.extra);
    }

    function owedOfMany(address wallet, address[] calldata quotes_) external view returns (IFloorAmm.Owed[] memory out) {
        out = new IFloorAmm.Owed[](quotes_.length);
        for (uint256 i; i < quotes_.length; ++i) {
            out[i] = owedOf(wallet, quotes_[i]);
        }
    }

    function handleOwed(bytes32 handleId, address quote) external view returns (uint256) {
        return FloorRewards.store().handleOwed[handleId][quote];
    }

    function handleWallet(bytes32 handleId) external view returns (address) {
        return FloorRewards.store().handleWallet[handleId];
    }

    function platformOwed(address quote) external view returns (uint256) {
        return FloorRewards.store().bucket[quote];
    }


    function holderBucket(address quote) external view returns (uint256) {
        return FloorRewards.store().holderBucket[quote];
    }


    function floorTokenAccrued(address quote) external view returns (uint256) {
        return FloorRewards.store().floorTokenAccrued[quote];
    }
}
