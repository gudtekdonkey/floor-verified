// SPDX-License-Identifier: MIT
pragma solidity ^0.8.28;

import {IFloorAmm} from "./interfaces/IFloorAmm.sol";
import {IFloorRouter} from "./interfaces/IFloorRouter.sol";
import {FloorQuoteAlias} from "./v2/FloorQuoteAlias.sol";

interface IERC20Min {
    function balanceOf(address) external view returns (uint256);
}

interface IERC20PermitMin {
    function permit(address owner, address spender, uint256 value, uint256 deadline, uint8 v, bytes32 r, bytes32 s)
        external;
}




















contract FloorRouter is IFloorRouter {
    address internal constant NATIVE = address(0);

    bytes4 internal constant UR_EXECUTE = 0x3593564c;

    address internal constant HYPERCORE_HYPE = 0x2222222222222222222222222222222222222222;
    bytes4 internal constant UR_EXECUTE_NO_DEADLINE = 0x24856bc3;

    IFloorAmm internal immutable _floorAmm;
    address internal immutable _router;

    uint256 private transient _locked;


    struct Base {
        uint256 quote;
        uint256 out;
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


    function sell(Sell calldata s) external nonReentrant returns (uint256 amountOut, uint256 quoteOut) {
        return _sell(s, false);
    }


    function sellWithPermit(Sell calldata s, uint256 permitDeadline, uint8 v, bytes32 r, bytes32 ss)
        external
        nonReentrant
        returns (uint256 amountOut, uint256 quoteOut)
    {
        if (s.path.length == 0) revert BadPath();

        try IERC20PermitMin(_floorAmm.launchToken(s.path[0]))
            .permit(msg.sender, address(this), s.tokensIn, permitDeadline, v, r, ss) {}
            catch {}
        return _sell(s, false);
    }









    function _sell(Sell calldata s, bool keep) internal returns (uint256 amountOut, uint256 quoteOut) {
        if (s.deadline != 0 && block.timestamp > s.deadline) revert Expired();
        uint256 n = s.path.length;
        if (n == 0 || s.minQuoteOut.length != n) revert BadPath();

        if (n > type(uint64).max) return _sell(s, keep);
        if (s.tokensIn == 0 || (s.to == address(0)) != keep) revert BadValue();
        if (!keep && _badTo(s.to)) revert BadValue();
        if (FloorQuoteAlias.refused(s.tokenOut)) revert BadValue();
        address quote = _checkPath(s.path);
        Base memory base = Base(_balance(quote), _balance(s.tokenOut), address(this).balance);

        uint256[] memory held = new uint256[](n);
        for (uint256 i; i < n; i++) {
            held[i] = IERC20Min(_floorAmm.launchToken(s.path[i])).balanceOf(address(this));
        }


        address amm = address(_floorAmm);
        if (!_call(_floorAmm.launchToken(s.path[0]), abi.encodeWithSelector(0x23b872dd, msg.sender, amm, s.tokensIn))) {
            revert TransferFailed();
        }
        quoteOut = _hop(s.path[0], s.minQuoteOut[0], n == 1 ? quote : _floorAmm.launchQuote(s.path[0]), s.deadline);

        for (uint256 i = 1; i < n; i++) {
            _transfer(_floorAmm.launchToken(s.path[i]), amm, quoteOut);
            quoteOut =
                _hop(s.path[i], s.minQuoteOut[i], i == n - 1 ? quote : _floorAmm.launchQuote(s.path[i]), s.deadline);
        }

        uint256 refundQuote;
        if (s.tokenOut == quote) {
            if (s.swapData.length != 0) revert SwapDataNotEmpty();
            amountOut = quoteOut;
        } else {
            uint256 swapIn = s.swapIn == type(uint256).max ? quoteOut : s.swapIn;
            if (swapIn == 0 || swapIn > quoteOut) revert QuoteShort();
            _swap(quote, swapIn, s.swapData);
            amountOut = _balance(s.tokenOut) - base.out;
        }
        if (!keep) amountOut = _payAt(s.tokenOut, s.to, amountOut);
        else if (s.tokenOut == NATIVE) base.native += amountOut;
        if (amountOut == 0 || amountOut < s.minOut) revert SlippageExceeded();
        refundQuote = _refund(quote, s.tokenOut, base);
        for (uint256 i; i < n; i++) {
            address t = _floorAmm.launchToken(s.path[i]);
            uint256 back = IERC20Min(t).balanceOf(address(this)) - held[i];
            if (back > 0) _transfer(t, msg.sender, back);
        }
        emit Sold(msg.sender, keep ? address(this) : s.to, s.path[0], s.tokensIn, n, s.tokenOut, quoteOut, amountOut, refundQuote);
    }




    struct In {
        uint256 amount;
        uint256 input;
        uint256 native;
        bool inAmm;
        uint256 ammRefund;
    }


    function buy(Buy calldata b) external payable nonReentrant returns (uint256 tokensOut, uint256 quoteIn) {
        if (FloorQuoteAlias.refused(b.tokenIn)) revert BadValue();
        In memory x;
        x.native = address(this).balance - msg.value;
        if (b.tokenIn == NATIVE) {
            if (msg.value == 0 || b.amountIn != 0) revert BadValue();
            x.amount = msg.value;
        } else {
            if (b.amountIn == 0 || msg.value != 0) revert BadValue();
            if (b.path.length == 0) revert BadPath();
            x.input = IERC20Min(b.tokenIn).balanceOf(address(this));
            if (b.tokenIn == _floorAmm.launchQuote(b.path[0])) {

                address amm = address(_floorAmm);
                uint256 before = IERC20Min(b.tokenIn).balanceOf(amm);
                if (!_call(b.tokenIn, abi.encodeWithSelector(0x23b872dd, msg.sender, amm, b.amountIn))) {
                    revert TransferFailed();
                }
                x.amount = IERC20Min(b.tokenIn).balanceOf(amm) - before;
                x.inAmm = true;
            } else {
                if (!_call(b.tokenIn, abi.encodeWithSelector(0x23b872dd, msg.sender, address(this), b.amountIn))) {
                    revert TransferFailed();
                }

                x.amount = IERC20Min(b.tokenIn).balanceOf(address(this)) - x.input;
            }
            if (x.amount == 0) revert BadValue();
        }
        return _buy(b, x);
    }


    function swap(Sell calldata s, Buy calldata b) external nonReentrant returns (uint256 tokensOut) {
        if (b.tokenIn != s.tokenOut) revert BadPath();
        if (FloorQuoteAlias.refused(b.tokenIn)) revert BadValue();
        if (b.amountIn != 0) revert BadValue();
        In memory x;
        x.native = address(this).balance;
        if (b.tokenIn != NATIVE) x.input = IERC20Min(b.tokenIn).balanceOf(address(this));
        (x.amount,) = _sell(s, true);
        if (x.amount == 0) revert BadValue();
        (tokensOut,) = _buy(b, x);
    }




    function _buy(Buy calldata b, In memory x) internal returns (uint256 tokensOut, uint256 quoteIn) {
        if (b.deadline != 0 && block.timestamp > b.deadline) revert Expired();
        uint256 n = b.path.length;
        if (n == 0 || b.minTokensOut.length != n) revert BadPath();
        if (b.to == address(0) || _badTo(b.to)) revert BadValue();
        address[] memory tokens = new address[](n);
        address quote = _checkBuyPath(b.path, tokens);
        uint256 quoteBase = _balance(quote);

        uint256[] memory held = new uint256[](n);
        for (uint256 i; i + 1 < n; i++) {
            held[i] = IERC20Min(tokens[i]).balanceOf(address(this));
        }

        if (b.tokenIn == quote) {
            if (b.swapData.length != 0) revert SwapDataNotEmpty();
            quoteIn = x.amount;
        } else {
            _swap(b.tokenIn, x.amount, b.swapData);

            quoteIn = _balance(quote) - quoteBase;
        }
        if (quoteIn == 0 || quoteIn < b.minQuoteIn) revert QuoteShort();

        tokensOut = _buyHops(b, tokens, quote, quoteIn, x);

        uint256 refundIn = _buyRefund(b.tokenIn, quote, x, quoteBase);
        for (uint256 i; i + 1 < n; i++) {
            uint256 back = IERC20Min(tokens[i]).balanceOf(address(this)) - held[i];
            if (back > 0) _transfer(tokens[i], msg.sender, back);
        }
        emit Bought(msg.sender, b.to, b.path[n - 1], b.tokenIn, x.amount, n, quoteIn, tokensOut, refundIn);
    }





    function _buyHops(Buy calldata b, address[] memory tokens, address quote, uint256 amount, In memory x)
        internal
        returns (uint256)
    {
        bool inAmm = x.inAmm;
        address amm = address(_floorAmm);
        uint256 n = b.path.length;
        for (uint256 i; i < n; i++) {
            address to = i == n - 1 ? b.to : address(this);
            uint256 before = IERC20Min(tokens[i]).balanceOf(to);
            if (i == 0 && quote == NATIVE) {
                _floorAmm.buyFor{value: amount}(b.path[0], amount, b.minTokensOut[0], to, b.deadline, msg.sender);
            } else {

                if (i > 0 || !inAmm) _transfer(i == 0 ? quote : tokens[i - 1], amm, amount);
                address refundTo = i == 0 && inAmm ? msg.sender : address(this);
                IFloorAmm.BuyResult memory r =
                    _floorAmm.buyFromBalanceFor(b.path[i], b.minTokensOut[i], to, refundTo, b.deadline, msg.sender);
                if (refundTo != address(this)) x.ammRefund = r.refund;
            }
            amount = IERC20Min(tokens[i]).balanceOf(to) - before;
            if (amount < b.minTokensOut[i]) revert SlippageExceeded();
        }
        return amount;
    }



    function _checkBuyPath(uint256[] calldata path, address[] memory tokens) internal view returns (address quote) {
        quote = _floorAmm.launchQuote(path[0]);
        tokens[0] = _floorAmm.launchToken(path[0]);
        for (uint256 i = 1; i < path.length; i++) {
            if (_floorAmm.launchQuote(path[i]) != tokens[i - 1]) revert BadPath();
            tokens[i] = _floorAmm.launchToken(path[i]);
        }
    }




    function _buyRefund(address tokenIn, address quote, In memory x, uint256 quoteBase)
        internal
        returns (uint256 refundIn)
    {
        if (tokenIn != NATIVE) {
            refundIn = IERC20Min(tokenIn).balanceOf(address(this)) - x.input;
            if (refundIn > 0) _transfer(tokenIn, msg.sender, refundIn);
            refundIn += x.ammRefund;
        }
        if (quote != NATIVE && quote != tokenIn) {
            uint256 back = IERC20Min(quote).balanceOf(address(this)) - quoteBase;
            if (back > 0) _transfer(quote, msg.sender, back);
        }
        uint256 nativeNow = address(this).balance;
        if (nativeNow > x.native) {
            uint256 back = nativeNow - x.native;
            if (tokenIn == NATIVE) refundIn = back;
            (bool ok,) = msg.sender.call{value: back}("");
            if (!ok) revert RefundFailed();
        }
    }


    function _checkPath(uint256[] calldata path) internal view returns (address quote) {
        quote = _floorAmm.launchQuote(path[0]);
        for (uint256 i = 1; i < path.length; i++) {
            if (quote == NATIVE || _floorAmm.launchToken(path[i]) != quote) revert BadPath();
            quote = _floorAmm.launchQuote(path[i]);
        }
    }


    function _hop(uint256 launchId, uint256 minQuoteOut, address quote, uint256 deadline)
        internal
        returns (uint256 got)
    {
        uint256 before = _balance(quote);
        _floorAmm.sellFromBalanceFor(launchId, minQuoteOut, address(this), deadline, msg.sender);
        got = _balance(quote) - before;
        if (got < minQuoteOut) revert SlippageExceeded();
    }





    function _swap(address quote, uint256 swapIn, bytes calldata swapData) internal {
        bool ok;
        bytes memory reason;
        bool payFirst = quote == NATIVE || _isUniversalRouterCall(swapData);
        uint256 dexHeld = payFirst ? _balanceOf(quote, _router) : 0;
        if (quote == NATIVE) {
            (ok, reason) = _router.call{value: swapIn}(swapData);
        } else if (payFirst) {
            _transfer(quote, _router, swapIn);
            (ok, reason) = _router.call(swapData);
        } else {
            _approve(quote, _router, swapIn);
            (ok, reason) = _router.call(swapData);
            _approve(quote, _router, 0);
        }
        if (!ok) revert SwapFailed(reason);
        if (payFirst && _balanceOf(quote, _router) > dexHeld) revert BadValue();
    }




    function _badTo(address to) internal view returns (bool) {
        return to == address(this) || to == address(_floorAmm) || to == _router || to == HYPERCORE_HYPE
            || uint160(to) >> 64 == uint160(0x20) << 88;
    }

    function _isUniversalRouterCall(bytes calldata swapData) internal pure returns (bool) {
        if (swapData.length < 4) return false;
        bytes4 sel = bytes4(swapData[:4]);
        return sel == UR_EXECUTE || sel == UR_EXECUTE_NO_DEADLINE;
    }



    function _refund(address quote, address tokenOut, Base memory base) internal returns (uint256 refundQuote) {
        if (quote != NATIVE && quote != tokenOut) {
            refundQuote = IERC20Min(quote).balanceOf(address(this)) - base.quote;
            if (refundQuote > 0) _transfer(quote, msg.sender, refundQuote);
        }
        uint256 nativeNow = address(this).balance;
        if (nativeNow > base.native) {
            uint256 back = nativeNow - base.native;
            if (quote == NATIVE) refundQuote = back;
            (bool ok,) = msg.sender.call{value: back}("");
            if (!ok) revert RefundFailed();
        }
    }

    function _pay(address asset, address to, uint256 amount) internal {
        if (amount == 0) return;
        if (asset == NATIVE) {
            (bool ok,) = to.call{value: amount}("");
            if (!ok) revert TransferFailed();
        } else {
            _transfer(asset, to, amount);
        }
    }



    function _payAt(address asset, address to, uint256 amount) internal returns (uint256) {
        uint256 before = _balanceOf(asset, to);
        _pay(asset, to, amount);
        return _balanceOf(asset, to) - before;
    }

    function _balance(address asset) internal view returns (uint256) {
        return _balanceOf(asset, address(this));
    }

    function _balanceOf(address asset, address holder) internal view returns (uint256) {
        return asset == NATIVE ? holder.balance : IERC20Min(asset).balanceOf(holder);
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
