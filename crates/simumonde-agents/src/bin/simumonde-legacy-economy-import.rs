//! Strict projection transport behind scripts/import-legacy-economy.py.
#[cfg(feature = "economy")]
fn main() -> std::process::ExitCode {
    if let Err(error) = importer::run() {
        eprintln!("legacy economy import: {error}");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(not(feature = "economy"))]
fn main() -> std::process::ExitCode {
    eprintln!("simumonde-legacy-economy-import requires the economy feature");
    std::process::ExitCode::FAILURE
}

#[cfg(feature = "economy")]
mod importer {
    use simumonde_agents::{
        MAX_AGENTS,
        food_queue::legacy_economy::{
            ImportedLegacyEconomy, ImportedLegacyMarket, LegacyEconomyV3, LegacyExtraMarket,
            import_economy_v3,
        },
        wage::Firm,
    };
    use std::io::{self, Read, Write};

    const MAGIC: &[u8; 8] = b"SMEV3P01";
    const MAX_FRAME: usize = MAGIC.len() + 13 * 8 + 1 + 3 * 8 + 8 + MAX_AGENTS * (4 * 16 + 8);
    const INVALID: &str = "invalid v3 projection framing";
    type Decode<T> = Result<T, &'static str>;

    fn read<const N: usize>(data: &mut &[u8]) -> Decode<[u8; N]> {
        let (field, tail) = data.split_first_chunk().ok_or(INVALID)?;
        *data = tail;
        Ok(*field)
    }
    fn number(data: &mut &[u8]) -> Decode<u64> {
        Ok(u64::from_le_bytes(read(data)?))
    }

    fn decode(mut data: &[u8]) -> Decode<ImportedLegacyEconomy> {
        data = data.strip_prefix(MAGIC).ok_or(INVALID)?;
        let v = u32::try_from(number(&mut data)?).map_err(|_| INVALID)?;
        let capacity = usize::try_from(number(&mut data)?).map_err(|_| INVALID)?;
        if v != 3 || !(1..=MAX_AGENTS).contains(&capacity) {
            return Err(INVALID);
        }
        let treasury = number(&mut data)?;
        let business_cash = [
            number(&mut data)?,
            number(&mut data)?,
            number(&mut data)?,
            number(&mut data)?,
        ];
        let food = number(&mut data)?;
        let food_price = number(&mut data)?;
        let farm_stock = number(&mut data)?;
        let sales = number(&mut data)?;
        let wages_paid = number(&mut data)?;
        let ledger_seq = number(&mut data)?;
        let east = match read::<1>(&mut data)?[0] {
            0 => None,
            1 => Some(LegacyExtraMarket {
                id: "market-east",
                stock: number(&mut data)?,
                cash: number(&mut data)?,
                price: number(&mut data)?,
            }),
            _ => return Err(INVALID),
        };
        let legacy = usize::try_from(u32::from_le_bytes(read(&mut data)?)).map_err(|_| INVALID)?;
        let eastern = usize::try_from(u32::from_le_bytes(read(&mut data)?)).map_err(|_| INVALID)?;
        if legacy > capacity * 3
            || eastern > capacity
            || data.len() != (legacy + eastern) * 16 + capacity * 8
        {
            return Err(INVALID);
        }
        let mut pairs = |len| {
            (0..len)
                .map(|_| Ok((number(&mut data)?, number(&mut data)?)))
                .collect::<Decode<Vec<_>>>()
        };
        let legacy_wage_arrears = pairs(legacy)?;
        let east_wage_arrears = pairs(eastern)?;
        let wallets = (0..capacity)
            .map(|_| number(&mut data))
            .collect::<Decode<Vec<_>>>()?;
        import_economy_v3(LegacyEconomyV3 {
            v,
            capacity,
            treasury,
            business_cash,
            food,
            food_price,
            farm_stock,
            sales,
            wages_paid,
            ledger_seq,
            extra_market_accounts: east.as_slice(),
            legacy_wage_arrears: &legacy_wage_arrears,
            east_wage_arrears: &east_wage_arrears,
            wallets: &wallets,
        })
        .map_err(|_| "invalid or unsupported v3 economic state")
    }

    pub fn run() -> Result<(), Box<dyn std::error::Error>> {
        if std::env::args_os().len() != 1 {
            return Err("this engine expects projection bytes on stdin; use scripts/import-legacy-economy.py for JSON".into());
        }
        let mut bytes = Vec::new();
        io::stdin()
            .lock()
            .take((MAX_FRAME + 1) as u64)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_FRAME {
            return Err("projection exceeds permitted capacity".into());
        }
        let state = decode(&bytes)?;
        let mut out = io::BufWriter::new(io::stdout().lock());
        emit(&state, &mut out)?;
        out.flush()?;
        Ok(())
    }

    fn market(out: &mut impl Write, value: ImportedLegacyMarket) -> io::Result<()> {
        write!(
            out,
            "{{\"stock\":{},\"cash\":{},\"price\":{}}}",
            value.stock, value.cash, value.price
        )
    }

    fn emit(s: &ImportedLegacyEconomy, out: &mut impl Write) -> io::Result<()> {
        write!(
            out,
            concat!(
                "{{\"scope\":\"economy-v3\",\"capacity\":{},\"treasury\":{},",
                "\"farm_stock\":{},\"farm_cash\":{},\"clinic_cash\":{},",
                "\"global_sales\":{},\"global_wages_paid\":{},\"global_ledger_seq\":{},\"central\":"
            ),
            s.wallets.len(),
            s.treasury,
            s.farm_stock,
            s.farm_cash,
            s.clinic_cash,
            s.global_sales,
            s.global_wages_paid,
            s.global_ledger_seq,
        )?;
        market(out, s.central)?;
        write!(out, ",\"east\":")?;
        if let Some(east) = s.east {
            market(out, east)?;
        } else {
            write!(out, "null")?;
        }
        write!(out, ",\"wallets\":[")?;
        for (i, wallet) in s.wallets.iter().enumerate() {
            if i != 0 {
                write!(out, ",")?;
            }
            write!(out, "{wallet}")?;
        }
        write!(out, "],\"claims\":[")?;
        for (i, claim) in s.claims.snapshot().enumerate() {
            if i != 0 {
                write!(out, ",")?;
            }
            let firm = match claim.firm {
                Firm::Farm => "farm",
                Firm::Clinic => "clinic",
                Firm::Market => "market",
                Firm::EastMarket => "market-east",
            };
            write!(
                out,
                "{{\"firm\":\"{firm}\",\"slot\":{},\"due\":{}}}",
                claim.slot, claim.due
            )?;
        }
        writeln!(out, "]}}")
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn rejects_malformed_or_oversized_projection_shape() {
            let mut input = MAGIC.to_vec();
            for value in [3u64, 1, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0] {
                input.extend_from_slice(&value.to_le_bytes());
            }
            input.extend_from_slice(&[0; 17]); // marker, two row counts, one wallet
            assert_eq!(decode(&input).unwrap().wallets, [0]);
            assert!(decode(&input[..input.len() - 1]).is_err());
            let mut too_many = input.clone();
            too_many[MAGIC.len() + 13 * 8 + 1] = 4;
            assert!(decode(&too_many).is_err());
            input.push(0);
            assert!(decode(&input).is_err());
        }
    }
}
