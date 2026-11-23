// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.28;


interface IFloorAmmHolders {


    function noteBurn(uint256 amount) external;



    function noteDead(uint256 balance) external;
}
