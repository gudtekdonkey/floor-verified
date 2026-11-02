





use super::book::{Book, Undo};
use super::book::{WalkUp, MAX_WALK_STEPS};
use super::fees::{cheaper, fee_total, net_from_gross, FeeAcc, FEE_LEGS, LEG_BACKING};
use super::relay::{relay, Relay};
use super::split::{split, Split, SplitIn, SplitRow};
use super::sqrt::Sqrt;
use super::supply::{s_circ, Supply};
use crate::MathError;


#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BookBuy {

    pub gross: u128,

    pub net: u128,

    pub refund: u128,
    pub tokens: u64,

    pub fees: [u128; FEE_LEGS],
    pub from_resale: u64,
    pub from_first: u64,
    pub steps: u8,
    pub budget_hit: bool,
    pub graduated_now: bool,

    pub bonding_money: u128,
    pub sqrt_before: Sqrt,
    pub sqrt_after: Sqrt,

    pub split: Split,

    pub relay: Relay,
}


#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BookSell {
    pub tokens_in: u64,

    pub unfilled: u64,

    pub gross: u128,
    pub fees: [u128; FEE_LEGS],

    pub out: u128,
    pub steps: u8,
    pub sqrt_before: Sqrt,
    pub sqrt_after: Sqrt,
    pub from_f: u128,
    pub from_k: u128,
    pub from_c: u128,

    pub relay: Relay,
}


#[inline(never)]
pub fn buy_with(book: &mut Book, row: &SplitRow, sup: Supply, gross: u128, min_tokens: u64, u: &mut Undo) -> Result<BookBuy, MathError> {
    buy_steps_with(book, row, sup, gross, min_tokens, MAX_WALK_STEPS, u)
}



#[inline(never)]
#[allow(clippy::too_many_arguments)]
pub fn buy_steps_with(book: &mut Book, row: &SplitRow, sup: Supply, gross: u128, min_tokens: u64, walk_steps: u8, u: &mut Undo) -> Result<BookBuy, MathError> {
    let acc = book.fee_acc();
    let ppm = acc.pre;
    let budget = net_from_gross(gross, &ppm);
    if budget == 0 {
        return Err(MathError::NothingToDo);
    }
    let before = book.sqrt_p;
    u.start(book);
    let r = buy_inner(book, row, sup, gross, min_tokens, budget, acc, before, walk_steps, u);
    if r.is_err() {
        u.rollback(book);
    }
    r
}








#[allow(clippy::too_many_arguments)]
fn buy_inner(b: &mut Book, row: &SplitRow, sup: Supply, gross: u128, min: u64, budget: u128, mut acc: FeeAcc, before: Sqrt, walk_steps: u8, u: &mut Undo) -> Result<BookBuy, MathError> {
    let ppm = acc.pre;
    let mut walked = b.walk_up_from(budget, WalkUp::default(), &mut acc, walk_steps, u)?;
    let c = cheaper(&ppm, &b.fees_at_memo(b.sqrt_p, &mut acc.memo));
    if c != ppm && walked.tokens > 0 {

        let spent = walked.money.checked_add(fee_total(&acc.legs())).ok_or(MathError::Overflow)?;
        let budget2 = net_from_gross(gross.checked_sub(spent).ok_or(MathError::Overflow)?, &c);
        if budget2 > 0 {
            walked = b.walk_up_from(budget2, walked, &mut acc, walk_steps, u)?;
        }
    }
    if walked.tokens == 0 {
        return Err(if b.tokens_held() == 0 { MathError::BookEmpty } else { MathError::NothingToDo });
    }
    if walked.tokens < min {
        return Err(MathError::SlippageExceeded);
    }
    let fees = acc.legs();
    let paid = walked.money.checked_add(fee_total(&fees)).ok_or(MathError::Overflow)?;
    let refund = gross.checked_sub(paid).ok_or(MathError::Overflow)?;
    b.floor = add(b.floor, fees[LEG_BACKING])?;
    let (mut sp, mut rl) = (Split::default(), Relay::default());
    if b.graduated {

        let s_new = s_circ(b, sup)?;
        let inp = SplitIn {
            sqrt_f: b.sqrt_f,
            sqrt_p1: b.sqrt_p,
            f_total: b.f_own(),
            f_claims: b.f_claims(),
            ck0: b.ck_money(),
            held: b.ck_held(),
            s_new,
        };

        if !u.bought().is_empty() {
            sp = split(row, &b.ranges[..b.n_ranges as usize], &inp, u.bought())?;
            b.floor = add(b.floor, sp.d_f)?;
            b.sqrt_f = sp.sqrt_f_new;
        }
        rl = relay(b, row, sp.ck_add, sp.ck_take, s_new)?;
    }
    Ok(BookBuy {
        gross,
        net: walked.money,
        refund,
        tokens: walked.tokens,
        fees,
        from_resale: walked.from_resale,
        from_first: walked.from_first,
        steps: walked.steps,
        budget_hit: walked.budget_hit,
        graduated_now: walked.graduated_now,
        bonding_money: walked.bonding_money,
        sqrt_before: before,
        sqrt_after: b.sqrt_p,
        split: sp,
        relay: rl,
    })
}

fn add(a: u128, b: u128) -> Result<u128, MathError> {
    a.checked_add(b).ok_or(MathError::Overflow)
}


#[inline(never)]
pub fn sell_with(book: &mut Book, row: &SplitRow, sup: Supply, tokens: u64, min_out: u128, u: &mut Undo) -> Result<BookSell, MathError> {
    if tokens == 0 {
        return Err(MathError::NothingToDo);
    }
    let before = book.sqrt_p;
    u.start(book);
    let r = sell_inner(book, row, sup, tokens, min_out, before, u);
    if r.is_err() {
        u.rollback(book);
    }
    r
}

fn sell_inner(b: &mut Book, row: &SplitRow, sup: Supply, tokens: u64, min: u128, before: Sqrt, u: &mut Undo) -> Result<BookSell, MathError> {

    let mut acc = b.fee_acc();
    let walked = b.walk_down_acc(tokens, &mut acc, u)?;
    let fees = acc.legs();
    let total = fee_total(&fees);
    if walked.tokens == 0 || walked.money <= total {
        return Err(if walked.money == 0 && b.money_held() == 0 {
            MathError::BookEmpty
        } else {
            MathError::NothingToDo
        });
    }
    let out = walked.money - total;
    if out < min {
        return Err(MathError::SlippageExceeded);
    }
    b.floor = add(b.floor, fees[LEG_BACKING])?;

    let rl = if b.graduated { relay(b, row, 0, 0, s_circ(b, sup)?)? } else { Relay::default() };
    Ok(BookSell {
        tokens_in: tokens,
        unfilled: tokens - walked.tokens,
        gross: walked.money,
        fees,
        out,
        steps: walked.steps,
        sqrt_before: before,
        sqrt_after: b.sqrt_p,
        from_f: walked.from_f,
        from_k: walked.from_k,
        from_c: walked.from_c,
        relay: rl,
    })
}




#[cfg(not(target_os = "solana"))]
pub fn buy(book: &mut Book, row: &SplitRow, sup: Supply, gross: u128, min_tokens: u64) -> Result<BookBuy, MathError> {
    let mut u = Undo::EMPTY;
    buy_with(book, row, sup, gross, min_tokens, &mut u)
}



#[cfg(not(target_os = "solana"))]
pub fn sell(book: &mut Book, row: &SplitRow, sup: Supply, tokens: u64, min_out: u128) -> Result<BookSell, MathError> {
    let mut u = Undo::EMPTY;
    sell_with(book, row, sup, tokens, min_out, &mut u)
}


pub fn quote_buy_mut(book: &mut Book, row: &SplitRow, sup: Supply, gross: u128, u: &mut Undo) -> Result<BookBuy, MathError> {
    let r = buy_with(book, row, sup, gross, 0, u);
    if r.is_ok() {
        u.rollback(book);
    }
    r
}


pub fn quote_sell_mut(book: &mut Book, row: &SplitRow, sup: Supply, tokens: u64, u: &mut Undo) -> Result<BookSell, MathError> {
    let r = sell_with(book, row, sup, tokens, 0, u);
    if r.is_ok() {
        u.rollback(book);
    }
    r
}


#[cfg(not(target_os = "solana"))]
pub fn quote_buy(book: &Book, row: &SplitRow, sup: Supply, gross: u128) -> Result<BookBuy, MathError> {
    let mut c = *book;
    buy(&mut c, row, sup, gross, 0)
}


#[cfg(not(target_os = "solana"))]
pub fn quote_sell(book: &Book, row: &SplitRow, sup: Supply, tokens: u64) -> Result<BookSell, MathError> {
    let mut c = *book;
    sell(&mut c, row, sup, tokens, 0)
}





#[cfg(not(target_os = "solana"))]
pub fn buy_min_tokens(b: &Book, row: &SplitRow, sup: Supply, gross: u128, slippage_bps: u16) -> Result<u64, MathError> {
    if slippage_bps > 10_000 {
        return Err(MathError::VaultShareOutOfRange);
    }
    if slippage_bps == 10_000 {
        return Ok(0);
    }
    let less = gross.checked_mul(10_000 - slippage_bps as u128).ok_or(MathError::Overflow)? / 10_000;
    let mut b = *b;
    Ok(buy(&mut b, row, sup, less, 0)?.tokens)
}
