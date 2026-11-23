// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.28;

import {FloorToken} from "../../token/FloorToken.sol";
import {HolderIndex} from "./HolderIndex.sol";
import {IFloorAmmHolders} from "./IFloorAmmHolders.sol";













contract FloorTokenIndexed is FloorToken, HolderIndex {
    address public constant DEAD = 0x000000000000000000000000000000000000dEaD;
    address internal constant ONE = 0x0000000000000000000000000000000000000001;
    address internal constant DEAD42069 = 0xdEAD000000000000000042069420694206942069;

    uint256 public constant TOKEN_SCALE = 1e12;

    error ZeroAddress();
    error NotProgram();

    event OptedIn(address indexed a);

    function transfer(address to, uint256 value) public virtual override returns (bool) {
        if (to == address(0)) revert ZeroAddress();
        return super.transfer(to, value);
    }

    function transferFrom(address from, address to, uint256 value) public virtual override returns (bool) {
        if (to == address(0)) revert ZeroAddress();
        return super.transferFrom(from, to, value);
    }

    function _neverCounted(address a) internal view returns (bool) {
        return a == address(0) || a == ONE || a == DEAD42069 || a == DEAD || a == program;
    }


    function _skipped(address a) internal view virtual returns (bool) {
        return _isContract(a) && !pos[a].flag;
    }



    function _isContract(address a) internal view returns (bool c) {
        assembly ("memory-safe") {
            let n := extcodesize(a)
            c := iszero(iszero(n))
            if eq(n, 23) {
                let m := mload(0x40)
                extcodecopy(a, m, 0, 3)
                c := iszero(eq(shr(232, mload(m)), 0xef0100))
            }
        }
    }

    function _counted(address a) internal view returns (bool) {
        return !_neverCounted(a) && !_skipped(a);
    }

    function _units(uint256 v) internal pure returns (uint64) {
        return uint64(v / TOKEN_SCALE);
    }

    function _update(address from, address to, uint256 value) internal virtual override {
        bool dead = to == DEAD;
        if (dead) to = address(0);
        bool cf = from != to && _counted(from);
        bool ct = from != to && _counted(to);

        bool rf = from != to && !cf && _stale(from);
        bool rt = from != to && !ct && _stale(to);
        uint256 toBefore = ct ? balanceOf(to) : 0;
        super._update(from, to, value);
        if (cf || ct || rf || rt) {
            Book memory b = hb;
            if (cf) _touch(b, from, _units(balanceOf(from)), 0);
            else if (rf) _release(b, from);
            if (ct) _touch(b, to, type(uint64).max, _units(balanceOf(to)) - _units(toBefore));
            else if (rt) _release(b, to);
            hb = b;
        }


        if (to == address(0)) IFloorAmmHolders(program).noteBurn(value);

        if ((to == ONE || to == DEAD42069) && from != to) {
            IFloorAmmHolders(program).noteDead(balanceOf(ONE) + balanceOf(DEAD42069));
        }
    }


    function _stale(address a) internal view returns (bool) {
        return pos[a].amount != 0 && !_neverCounted(a);
    }

    modifier onlyProgram() {
        if (msg.sender != program) revert NotProgram();
        _;
    }



    function addReward(uint256 amount) external onlyProgram {
        _addReward(amount);
    }


    function takeOwed(address wallet) external onlyProgram returns (uint256) {
        return _takeOwed(wallet);
    }



    function releaseSkipped(address a) external {
        if (_neverCounted(a) || !_skipped(a) || pos[a].amount == 0) return;
        Book memory b = hb;
        _release(b, a);
        hb = b;
    }






    function optIn() external {
        address a = msg.sender;
        if (_neverCounted(a) || pos[a].flag) return;
        Book memory b = hb;
        if (_isContract(a) && pos[a].amount != 0) _release(b, a);
        Pos memory p = pos[a];
        _settle(b, p);
        b.w -= p.amount;
        uint64 v = _units(balanceOf(a));
        (p.amount, p.flag) = (v, true);
        pos[a] = p;
        b.w += v;
        hb = b;
        emit OptedIn(a);
    }

    function optedIn(address a) external view returns (bool) {
        return pos[a].flag;
    }


    function positionOf(address a)
        external
        view
        returns (uint64 amount, uint64 avgTs, uint128 owed, bool matured, uint128 indexSnap)
    {
        Pos memory p = _positionView(a);
        return (p.amount, 0, p.owed, true, p.indexSnap);
    }


    function bookState()
        external
        view
        returns (uint128 index, uint64 wMatured, uint64 wPending, uint128 carry, uint128 dust)
    {
        return (hb.index, hb.w, 0, ht.carry, 0);
    }

    function bookTotals() external view returns (uint128 bookedTotal, uint128 paidTotal) {
        return (ht.bookedTotal, ht.paidTotal);
    }
}
