// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.28;

import {ERC20Upgradeable} from "@openzeppelin/contracts-upgradeable/token/ERC20/ERC20Upgradeable.sol";
import {FloorTokenIndexed} from "./FloorTokenIndexed.sol";
import {IFloorAmmMoves} from "./IFloorAmmMoves.sol";








contract FloorTokenIndexedV2 is FloorTokenIndexed {


    function _update(address from, address to, uint256 value) internal virtual override {
        bool dead = to == DEAD;
        if (dead) to = address(0);
        bool cf = from != to && _counted(from);
        bool ct = from != to && _counted(to);

        bool rf = from != to && !cf && _stale(from);
        bool rt = from != to && !ct && _stale(to);
        uint256 toBefore = ct ? balanceOf(to) : 0;
        ERC20Upgradeable._update(from, to, value);
        uint256 fb = from == address(0) ? 0 : balanceOf(from);
        uint256 tb = to == address(0) ? 0 : balanceOf(to);
        if (cf || ct || rf || rt) {
            Book memory b = hb;
            if (cf) _touch(b, from, _units(fb), 0);
            else if (rf) _release(b, from);
            if (ct) _touch(b, to, type(uint64).max, _units(tb) - _units(toBefore));
            else if (rt) _release(b, to);
            hb = b;
        }
        if (from != address(0)) _noteMove(from, to, value, fb, tb);
    }


    function _noteMove(address from, address to, uint256 value, uint256 fb, uint256 tb) internal virtual {
        IFloorAmmMoves(program).noteMove(from, to, value, fb, tb);
    }
}
