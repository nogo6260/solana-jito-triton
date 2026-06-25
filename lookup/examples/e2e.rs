use shm_stream::query::client::Client;
use solana_account::AccountSharedData;
use solana_address_lookup_table_interface;
use solana_lookup::*;
use solana_pubkey::Pubkey;
use solana_runtime::{
    bank::Bank,
    bank_forks::BankForks,
    genesis_utils::{GenesisConfigInfo, create_genesis_config},
};
use solana_signer::Signer;
use std::thread;
use std::time::{Duration, Instant};

const MINT_LAMPORTS: u64 = 1_000_000_000;

fn connect() -> Client {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match Client::connect(DEFAULT_ADDR) {
            Ok(c) => return c,
            Err(_) => {
                if Instant::now() > deadline {
                    panic!("timed out connecting to {DEFAULT_ADDR}");
                }
                thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

fn main() {
    // 1. setup genesis + bank
    let GenesisConfigInfo {
        genesis_config,
        mint_keypair,
        ..
    } = create_genesis_config(MINT_LAMPORTS);
    let bank = Bank::new_for_benches(&genesis_config);

    // 2. create & store an address-lookup-table account in the bank
    let lookup_addr = Pubkey::new_unique();
    let lookup_owner = solana_address_lookup_table_interface::program::id();
    let lookup_data = b"lookup-table-data-0123456789";
    let mut account =
        AccountSharedData::new(lookup_data.len() as u64, lookup_data.len(), &lookup_owner);
    account.set_data_from_slice(lookup_data);
    bank.store_account(&lookup_addr, &account);
    bank.force_flush_accounts_cache();

    // 3. wrap into bank-forks so the server can serve lookups
    let bank_forks = BankForks::new_rw_arc(bank);
    let bp = BankProvider(bank_forks);

    // 4. spawn server
    let _ = std::fs::remove_file(DEFAULT_ADDR);
    let handle = spawn_server(bp, None).expect("spawn server");
    thread::sleep(Duration::from_millis(500));

    // 5. connect client
    let mut client = connect();

    // 6. query the stored lookup-table account → should return data
    let results = client.batch_query(&[lookup_addr.to_bytes()]);
    assert_eq!(results.len(), 1);
    assert!(results[0].as_deref() == Some(&lookup_data[..]));

    // 7. query a non-existent key → should return None
    let unknown = Pubkey::new_unique();
    let results = client.batch_query(&[unknown.to_bytes()]);
    assert!(results[0].is_none());

    // 8. query the mint key (wrong owner) → should return None
    let results = client.batch_query(&[mint_keypair.pubkey().to_bytes()]);
    assert!(results[0].is_none());

    // 9. batch query: one found + one not-found
    let results = client.batch_query(&[lookup_addr.to_bytes(), unknown.to_bytes()]);
    assert_eq!(results.len(), 2);
    assert!(results[0].is_some());
    assert!(results[1].is_none());

    println!("===== all e2e assertions passed =====");

    // cleanup: drop client, handle auto-joins, remove socket
    drop(handle);
    let _ = std::fs::remove_file(DEFAULT_ADDR);
}
