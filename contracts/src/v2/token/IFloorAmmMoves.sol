// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.28;



interface IFloorAmmMoves {



    function noteMove(address from, address to, uint256 value, uint256 fromBalance, uint256 toBalance) external;
}
