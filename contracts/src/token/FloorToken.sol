// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.28;

import {ERC20Upgradeable} from "@openzeppelin/contracts-upgradeable/token/ERC20/ERC20Upgradeable.sol";
import {ERC20PermitUpgradeable} from
    "@openzeppelin/contracts-upgradeable/token/ERC20/extensions/ERC20PermitUpgradeable.sol";
import {Strings} from "@openzeppelin/contracts/utils/Strings.sol";


interface IMetadataBase {
    function metadataBase() external view returns (string memory);
}






contract FloorToken is ERC20PermitUpgradeable {

    uint256 public constant TOTAL_SUPPLY = 1_000_000_000 ether;


    address public program;

    uint256 public launchId;

    string public metadataURI;


    constructor() {
        _disableInitializers();
    }


    function initialize(string calldata name_, string calldata symbol_, uint256 launchId_) external initializer {
        __ERC20_init(name_, symbol_);
        __ERC20Permit_init(name_);
        program = msg.sender;
        launchId = launchId_;
        metadataURI = string.concat(IMetadataBase(msg.sender).metadataBase(), "/", Strings.toHexString(address(this)), ".json");
        _mint(msg.sender, TOTAL_SUPPLY);
    }


    function burn(uint256 amount) external {
        _burn(msg.sender, amount);
    }


    function burnFrom(address from, uint256 amount) external {
        _spendAllowance(from, msg.sender, amount);
        _burn(from, amount);
    }
}
