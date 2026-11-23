// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IFloorAmm} from "./interfaces/IFloorAmm.sol";
import {IFloorZap} from "./interfaces/IFloorZap.sol";

interface IERC20Balance {
    function balanceOf(address) external view returns (uint256);
}









contract FloorZap is IFloorZap {
    address internal constant NATIVE = address(0);

    IFloorAmm internal immutable _floorAmm;
    address internal immutable _router;

    bytes4 internal constant UR_EXECUTE = 0x3593564c;
    bytes4 internal constant UR_EXECUTE_NO_DEADLINE = 0x24856bc3;

    uint256 private transient _locked;


    struct Order {
        uint256 launchId;
        address tokenIn;
        uint256 amount;
        uint256 minQuoteIn;
        uint256 minTokensOut;
        address to;
        uint256 deadline;
    }


    struct Base {
        uint256 input;
        uint256 quote;
        uint256 native;
    }

    error NoRouterCode();
    error ApproveFailed();
    error TransferFailed();
    error RefundFailed();

    constructor(IFloorAmm floorAmm_, address router_) {
        if (router_.code.length == 0) revert NoRouterCode();
        _floorAmm = floorAmm_;
        _router = router_;
    }

    modifier nonReentrant() {
        if (_locked != 0) revert Reentrancy();
        _locked = 1;
        _;
        _locked = 0;
    }


    function floorAmm() external view returns (IFloorAmm) {
        return _floorAmm;
    }


    function router() external view returns (address) {
        return _router;
    }


    function buyWithEth(
        uint256 launchId,
        bytes calldata swapData,
        uint256 minQuoteIn,
        uint256 minTokensOut,
        address to,
        uint256 deadline
    ) external payable nonReentrant returns (uint256 tokensOut, uint256 quoteIn) {
        if (msg.value == 0) revert BadValue();
        uint256 native = address(this).balance - msg.value;
        return _zap(
            Order(launchId, NATIVE, msg.value, minQuoteIn, minTokensOut, to, deadline),
            Base(native, 0, native),
            swapData
        );
    }



    function buyWithToken(
        uint256 launchId,
        address tokenIn,
        uint256 amountIn,
        bytes calldata swapData,
        uint256 minQuoteIn,
        uint256 minTokensOut,
        address to,
        uint256 deadline
    ) external nonReentrant returns (uint256 tokensOut, uint256 quoteIn) {
        if (amountIn == 0 || tokenIn == NATIVE) revert BadValue();
        uint256 inputBase = IERC20Balance(tokenIn).balanceOf(address(this));
        if (!_call(tokenIn, abi.encodeWithSelector(0x23b872dd, msg.sender, address(this), amountIn))) {
            revert TransferFailed();
        }
        uint256 received = IERC20Balance(tokenIn).balanceOf(address(this)) - inputBase;
        if (received == 0) revert BadValue();
        return _zap(
            Order(launchId, tokenIn, received, minQuoteIn, minTokensOut, to, deadline),
            Base(inputBase, 0, address(this).balance),
            swapData
        );
    }

    function _zap(Order memory o, Base memory base, bytes calldata swapData)
        internal
        returns (uint256 tokensOut, uint256 quoteIn)
    {
        if (o.deadline != 0 && block.timestamp > o.deadline) revert Expired();
        address quote = _floorAmm.launchQuote(o.launchId);
        if (quote == o.tokenIn) {
            if (swapData.length != 0) revert SwapDataNotEmpty();
            quoteIn = o.amount;
        } else {
            base.quote = _balance(quote);
            _swap(o.tokenIn, o.amount, swapData);

            quoteIn = _balance(quote) - base.quote;
        }
        if (quoteIn == 0 || quoteIn < o.minQuoteIn) revert QuoteShort();

        IFloorAmm.BuyResult memory r;
        if (quote == NATIVE) {
            r = _floorAmm.buy{value: quoteIn}(o.launchId, quoteIn, o.minTokensOut, o.to, o.deadline);
        } else {
            _approve(quote, address(_floorAmm), quoteIn);
            r = _floorAmm.buy(o.launchId, quoteIn, o.minTokensOut, o.to, o.deadline);
            _approve(quote, address(_floorAmm), 0);
        }
        tokensOut = r.tokensOut;
        if (tokensOut < o.minTokensOut) revert SlippageExceeded();

        (uint256 refundIn, uint256 refundQuote) = _refund(o.tokenIn, quote, base);
        emit Zapped(msg.sender, o.to, o.launchId, o.tokenIn, o.amount, quoteIn, tokensOut, refundIn, refundQuote);
    }



    function _swap(address tokenIn, uint256 amount, bytes calldata swapData) internal {
        bool ok;
        bytes memory reason;
        if (tokenIn == NATIVE) {
            (ok, reason) = _router.call{value: amount}(swapData);
        } else if (_isUniversalRouterCall(swapData)) {
            _transfer(tokenIn, _router, amount);
            (ok, reason) = _router.call(swapData);
        } else {
            _approve(tokenIn, _router, amount);
            (ok, reason) = _router.call(swapData);
            _approve(tokenIn, _router, 0);
        }
        if (!ok) revert SwapFailed(reason);
    }

    function _isUniversalRouterCall(bytes calldata swapData) internal pure returns (bool) {
        if (swapData.length < 4) return false;
        bytes4 sel = bytes4(swapData[:4]);
        return sel == UR_EXECUTE || sel == UR_EXECUTE_NO_DEADLINE;
    }



    function _refund(address tokenIn, address quote, Base memory base)
        internal
        returns (uint256 refundIn, uint256 refundQuote)
    {
        if (tokenIn != NATIVE) {
            refundIn = IERC20Balance(tokenIn).balanceOf(address(this)) - base.input;
            if (refundIn > 0) _transfer(tokenIn, msg.sender, refundIn);
        }
        if (quote != NATIVE && quote != tokenIn) {
            refundQuote = IERC20Balance(quote).balanceOf(address(this)) - base.quote;
            if (refundQuote > 0) _transfer(quote, msg.sender, refundQuote);
        }
        uint256 nativeNow = address(this).balance;
        if (nativeNow > base.native) {
            uint256 back = nativeNow - base.native;
            if (tokenIn == NATIVE) refundIn = back;
            else if (quote == NATIVE) refundQuote = back;
            (bool ok,) = msg.sender.call{value: back}("");
            if (!ok) revert RefundFailed();
        }
    }

    function _balance(address asset) internal view returns (uint256) {
        return asset == NATIVE ? address(this).balance : IERC20Balance(asset).balanceOf(address(this));
    }


    function _approve(address token, address spender, uint256 amount) internal {
        if (!_call(token, abi.encodeWithSelector(0x095ea7b3, spender, amount))) {
            if (amount == 0 || !_call(token, abi.encodeWithSelector(0x095ea7b3, spender, 0))) revert ApproveFailed();
            if (!_call(token, abi.encodeWithSelector(0x095ea7b3, spender, amount))) revert ApproveFailed();
        }
    }

    function _transfer(address token, address to, uint256 amount) internal {
        if (!_call(token, abi.encodeWithSelector(0xa9059cbb, to, amount))) revert TransferFailed();
    }


    function _call(address token, bytes memory data) private returns (bool) {
        (bool ok, bytes memory ret) = token.call(data);
        if (!ok) return false;
        if (ret.length == 0) return token.code.length > 0;
        return ret.length >= 32 && abi.decode(ret, (bool));
    }


    receive() external payable {
        if (msg.sender != _router && msg.sender != address(_floorAmm)) revert NotRouter();
    }
}
