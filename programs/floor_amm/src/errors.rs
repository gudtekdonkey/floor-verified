use anchor_lang::prelude::*;


#[error_code]
pub enum FloorError {
    #[msg("signer is not the authority this instruction needs")]
    NotAuthority,
    #[msg("signer is not the program's upgrade authority")]
    NotUpgradeAuthority,
    #[msg("the preset row fails spec_ok")]
    PresetInvalid,
    #[msg("the preset id is not the next one (ids are append-only; 0 is reserved)")]
    PresetIdNotNext,
    #[msg("the preset is deleted")]
    PresetDeleted,
    #[msg("the preset is disabled")]
    PresetDisabled,
    #[msg("the quote mint is not listed or is disabled")]
    QuoteNotListed,
    #[msg("creates are paused (governance's switch; trading is never paused)")]
    CreatesPaused,
    #[msg("the Team Buy is over the preset's share of the window")]
    CreatorBuyTooLarge,
    #[msg("fewer tokens out than the minimum")]
    SlippageExceeded,
    #[msg("nothing to do")]
    NothingToDo,
    #[msg("arithmetic overflow")]
    Overflow,
    #[msg("the math refused (floor-math)")]
    MathFailed,
    #[msg("an account does not match the launch")]
    BadAccount,
    #[msg("a booked claim is not held by the vault")]
    ClaimsShort,
    #[msg("the Team Buy is still locked")]
    Locked,
    #[msg("an amount over what is owed")]
    OverOwed,
    #[msg("an unknown claim type bit")]
    UnknownClaimType,
    #[msg("the Team Slot rate is over the preset's maximum")]
    TeamSlotRateOverMax,
    #[msg("the Team Slot is full (10 members)")]
    TeamSlotFull,
    #[msg("a paid Team Slot member can never be removed")]
    TeamSlotPaid,
    #[msg("the Team Slot already exists or the member is already in it")]
    TeamSlotExists,
    #[msg("no such Team Slot request")]
    TeamSlotNoRequest,
    #[msg("a sell of more tokens than are outside")]
    SellTooLarge,
    #[msg("the trader reference is already open with other tiers")]
    TraderRefMismatch,
    #[msg("invalid argument")]
    BadArgument,
    #[msg("the decimals are not the program's")]
    BadDecimals,
    #[msg("the migrated amount does not match the copied credits")]
    GenesisMismatch,
    #[msg("the Team Slot member is not a pending handle with this id")]
    NotPendingHandle,
    #[msg("credit_backing needs tokens outside (S_out > 0)")]
    NobodyBacked,
    #[msg("the claims page is full; take the next page")]
    PageFull,
    #[msg("the wallet does not hold this role on the subject")]
    RoleNotHeld,

    #[msg("the genesis raise is not in the state this needs")]
    GenesisWrongState,
    #[msg("the old floor_launch raise is not marked migrated, or is graduated")]
    GenesisNotMigrated,
    #[msg("an old genesis account is not the live program's (owner, address or layout)")]
    GenesisBadRecord,
    #[msg("the genesis raise has ended")]
    GenesisRaiseEnded,
    #[msg("the genesis raise has not ended")]
    GenesisRaiseNotEnded,
    #[msg("the wallet has no migrated credit to refund")]
    GenesisNotMigratedWallet,
    #[msg("the preset has no window")]
    GenesisBadPreset,
    #[msg("the raise did not buy the whole window")]
    GenesisOpenFailed,
    #[msg("the genesis vault holds less than the raise")]
    GenesisVaultShort,
    #[msg("no metadata host is set (set_metadata_base); creates wait for it, since the metadata is immutable")]
    MetadataBaseUnset,
    #[msg("the metadata host must be https:// ipfs:// or ar://, printable ASCII with no space, no trailing slash, at most 72 bytes")]
    MetadataBaseInvalid,
    #[msg("no treasury is set: the platform bucket withdraws only to Config.treasury (S6)")]
    TreasuryNotSet,

    #[msg("only Config.price_updater writes a quote's price (none set = nobody; governance and the timelock included)")]
    NotPriceUpdater,

    #[msg("a Team Slot member cannot be the zero key (its share would be paid to nobody)")]
    BadMember,

    #[msg("the wallet is not on the genesis list (a bad or over-long proof, or no list)")]
    GenesisNotListed,
    #[msg("the wallet's listed allowance is used up")]
    GenesisListedAllowanceUsed,

    #[msg("a launch of this preset cannot open on this quote (its declared price and decimals; floor-math Launch::quote_opens)")]
    QuoteRowCannotOpen,
    #[msg("nothing of the quote arrived in the vault (a transfer fee took all of it)")]
    QuoteTransferShort,

    #[msg("the preset row has not passed every listing step (check_preset)")]
    PresetUnchecked,
    #[msg("the refund would leave the receiving account under rent; it stays owed (name a funded account)")]
    GenesisRefundUnderRent,
    #[msg("the genesis refund dust is known only once every live credit has claimed")]
    GenesisDustNotYet,

    #[msg("the conversion reached $FLOOR's cap + $WAGMI's (USDC): no more SOL is converted, the rest is refunded")]
    GenesisConvertCapped,
    #[msg("the SOL quote's registry price is older than GENESIS_PRICE_MAX_AGE_SECS (the price updater refreshes it)")]
    GenesisPriceStale,
    #[msg("the conversion would cost more USDC than max_usdc")]
    GenesisConvertSlippage,
    #[msg("the genesis raise's SOL is not converted up to the caps yet (convert_genesis_sol)")]
    GenesisSolNotConverted,
    #[msg("$WAGMI's genesis is not in that state (pin before the open; open once, after $FLOOR's open; claim after it)")]
    GenesisWagmiWrongState,
    #[msg("no $WAGMI row is pinned (set_genesis_wagmi_preset)")]
    GenesisWagmiNoPreset,
    #[msg("$FLOOR is not a listed, enabled Token-2022 quote (governance add_quote after the open)")]
    GenesisWagmiQuoteNotListed,

    #[msg("no holder destination is set: the holder bucket withdraws only to Config.holder_dest (set_holder_dest)")]
    HolderDestNotSet,

    #[msg("only a Team Slot member that is IN (a wallet) spends its Team Share on this launch")]
    NotTeamMember,

    #[msg("the burn is more than this place's Team Buy")]
    BurnTooLarge,

    #[msg("nothing to settle: cover_pending is 0")]
    NothingToSettle,
    #[msg("the holder position already exists")]
    HolderPositionExists,
    #[msg("the holder position's owner still holds tokens")]
    HolderPositionNotEmpty,
    #[msg("the holder book does not belong to this launch")]
    HolderBookMismatch,
    #[msg("the token account is not owned by the incinerator or the System Program, or is not this launch's mint")]
    DeadAccountNotDead,
    #[msg("the transfer-hook accounts are missing")]
    HookAccountsMissing,
    #[msg("the row has too many ranges")]
    RowTooManyRanges,
    #[msg("the row fails the feasibility check")]
    RowNotFeasible,
    #[msg("the OG Users are full: OG_MAX windows are set on this chain")]
    OgFull,

    #[msg("the Deal Fee is above the governance cap (Config.deal_fee_cap_bps)")]
    DealFeeOverCap,
    #[msg("this Team Slot member's Deal Fee is set once and never changes")]
    DealFeeFixed,

    #[msg("deal escrow steps: 1 ..= 8, targets above 0 and strictly ascending, amounts above 0, the total within u64")]
    DealEscrowSteps,
    #[msg("deal escrow expiry is less than 1 day away")]
    DealEscrowExpiry,
    #[msg("the launch's market cap is under this step's target")]
    DealEscrowTarget,
    #[msg("this deal escrow step was never armed")]
    DealEscrowNotArmed,
    #[msg("less than 1 hour since this deal escrow step was armed")]
    DealEscrowTooSoon,
    #[msg("this deal escrow step is already armed, released or refunded")]
    DealEscrowDone,
    #[msg("the deal escrow has expired")]
    DealEscrowExpired,
    #[msg("the deal escrow has not expired")]
    DealEscrowNotExpired,
    #[msg("the deal escrow vault did not receive the whole total (a transfer-fee asset is refused)")]
    DealEscrowFunding,
    #[msg("only the deal escrow's launcher or its KOL may agree to cancel it")]
    DealEscrowNotParty,

    #[msg("deal escrow agency: a payee needs 1 ..= 3,000 bps, no payee needs 0")]
    DealEscrowAgency,
    #[msg("this deal escrow step needs no proof")]
    DealEscrowProofNotRequired,
    #[msg("this deal escrow step's proof cannot move from its state (a window is open, it is armed, or nothing is open to object to)")]
    DealEscrowProofState,
    #[msg("this deal escrow step's objection window has closed")]
    DealEscrowWindowClosed,
    #[msg("this deal escrow step was objected to once already")]
    DealEscrowNoObjectionLeft,
    #[msg("this deal escrow step's proof is not armed")]
    DealEscrowNotProven,
    #[msg("this instruction does not serve this deal escrow's version (a v3 escrow uses the v3 arm and release)")]
    DealEscrowVersion,

    #[msg("the launch's referred-volume book is full")]
    RefVolumeBookFull,

    #[msg("the signer or target is not a member of this Office")]
    OfficeNotMember,
    #[msg("only this Office's controller may do this")]
    OfficeNotController,
    #[msg("this Office is full")]
    OfficeFull,
    #[msg("already a member of this Office")]
    OfficeAlreadyMember,
    #[msg("a Spending Share over 10,000 bps, or the shares together over 10,000")]
    OfficeShareSum,
    #[msg("this buy passes the member's Spending Share of the pool")]
    OfficeOverShare,
    #[msg("this buy passes the pool's cash")]
    OfficeNoCash,
    #[msg("the pool's positions are full (or a merge would pass the cap)")]
    OfficePositions,
    #[msg("a zero deposit or buy")]
    OfficeZeroAmount,
    #[msg("this deposit mints no units, or the pool has no units")]
    OfficeZeroUnits,
    #[msg("the pool has units and is worth 0")]
    OfficeZeroValue,
    #[msg("more units or tokens than held")]
    OfficeNotHeld,
    #[msg("a merge needs two full Offices of the same size")]
    OfficeMergeSize,
    #[msg("the merged Office would pass the member ceiling")]
    OfficeNotMergeable,
    #[msg("this accept does not match the merge proposal")]
    OfficeMergeMismatch,
    #[msg("only the position's buyer or the controller may sell it")]
    OfficeNotSeller,
    #[msg("the launch or the other pool is in another quote")]
    OfficeWrongQuote,
    #[msg("the controller leaves only as the last member: hand over first")]
    OfficeControllerLeaves,
    #[msg("the total out is under the minimum")]
    OfficeSlippage,
    #[msg("an Office amount passed its width")]
    OfficeOverflow,
    #[msg("this office_id is used or zero")]
    OfficeExists,
    #[msg("a merge is in flight on this Office: only its steps run until it finishes")]
    OfficeMergeLocked,
    #[msg("no merge is in flight between these Offices")]
    OfficeNoMerge,

    #[msg("the agency deal's roster is not valid (count, keys, shares, or the required KOLs)")]
    AgencyDealRoster,
    #[msg("the agency deal is not in a state that allows this")]
    AgencyDealState,
    #[msg("the agency deal's required count and hash disagree, or more than 10 are required")]
    AgencyDealRequired,
}
