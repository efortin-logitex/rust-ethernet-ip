mod plc_sim;

use plc_sim::{LaterFragmentFault, SimBehavior, SimulatedPlc};
use rust_ethernet_ip::error::EtherNetIpError;
use rust_ethernet_ip::{ArrayKind, BatchConfig, BatchError, BatchOperation, EipClient, PlcValue};

#[tokio::test]
async fn simulated_plc_read_write_dint() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");

    let initial = client.read_tag("DINT_TAG").await.expect("read");
    assert_eq!(initial, PlcValue::Dint(1234));

    client
        .write_tag("DINT_TAG", PlcValue::Dint(4321))
        .await
        .expect("write");

    let updated = client.read_tag("DINT_TAG").await.expect("read");
    assert_eq!(updated, PlcValue::Dint(4321));
}

#[tokio::test]
async fn simulated_plc_read_write_dint_bit_syntax() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");

    client
        .write_tag("DINT_TAG", PlcValue::Dint(0))
        .await
        .expect("clear DINT");

    assert_eq!(
        client.read_tag("DINT_TAG.0").await.expect("read bit 0"),
        PlcValue::Bool(false)
    );
    assert_eq!(
        client.read_tag("DINT_TAG.15").await.expect("read bit 15"),
        PlcValue::Bool(false)
    );
    assert_eq!(
        client.read_tag("DINT_TAG.31").await.expect("read bit 31"),
        PlcValue::Bool(false)
    );

    client
        .write_tag("DINT_TAG.0", PlcValue::Bool(true))
        .await
        .expect("write bit 0");
    client
        .write_tag("DINT_TAG.15", PlcValue::Bool(true))
        .await
        .expect("write bit 15");
    client
        .write_tag("DINT_TAG.31", PlcValue::Bool(true))
        .await
        .expect("write bit 31");

    assert_eq!(
        client.read_tag("DINT_TAG.0").await.expect("read bit 0"),
        PlcValue::Bool(true)
    );
    assert_eq!(
        client.read_tag("DINT_TAG.15").await.expect("read bit 15"),
        PlcValue::Bool(true)
    );
    assert_eq!(
        client.read_tag("DINT_TAG.31").await.expect("read bit 31"),
        PlcValue::Bool(true)
    );
    assert_eq!(
        client.read_tag("DINT_TAG").await.expect("read DINT"),
        PlcValue::Dint(0x8000_8001u32 as i32)
    );

    client
        .write_tag("DINT_TAG.15", PlcValue::Bool(false))
        .await
        .expect("clear bit 15");

    assert_eq!(
        client.read_tag("DINT_TAG").await.expect("read DINT"),
        PlcValue::Dint(0x8000_0001u32 as i32)
    );
}

#[tokio::test]
async fn simulated_plc_read_write_bool_real_string() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");

    let bool_val = client.read_tag("BOOL_TAG").await.expect("read");
    assert_eq!(bool_val, PlcValue::Bool(true));

    let real_val = client.read_tag("REAL_TAG").await.expect("read");
    assert_eq!(real_val, PlcValue::Real(3.0));

    let string_val = client.read_tag("STRING_TAG").await.expect("read");
    assert_eq!(string_val, PlcValue::String("Hello PLC".to_string()));

    client
        .write_tag("BOOL_TAG", PlcValue::Bool(false))
        .await
        .expect("write");
    client
        .write_tag("REAL_TAG", PlcValue::Real(std::f32::consts::TAU))
        .await
        .expect("write");
    client
        .write_tag("STRING_TAG", PlcValue::String("Updated".to_string()))
        .await
        .expect("write");

    let bool_updated = client.read_tag("BOOL_TAG").await.expect("read");
    assert_eq!(bool_updated, PlcValue::Bool(false));

    let real_updated = client.read_tag("REAL_TAG").await.expect("read");
    assert_eq!(real_updated, PlcValue::Real(std::f32::consts::TAU));

    let string_updated = client.read_tag("STRING_TAG").await.expect("read");
    assert_eq!(string_updated, PlcValue::String("Updated".to_string()));
}

#[tokio::test]
async fn simulated_plc_string_write_shorter_value_clears_residue() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");

    client
        .write_tag("STRING_TAG", PlcValue::String("LongerValue".to_string()))
        .await
        .expect("write longer string");
    client
        .write_tag("STRING_TAG", PlcValue::String("Hi".to_string()))
        .await
        .expect("write shorter string");

    let updated = client.read_tag("STRING_TAG").await.expect("read");
    assert_eq!(updated, PlcValue::String("Hi".to_string()));
}

#[tokio::test]
async fn simulated_plc_large_custom_string_round_trips_with_fragmentation() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");

    let initial = client
        .read_string_tag("LARGE_STRING")
        .await
        .expect("fragmented read large string");
    assert_eq!(initial, "Large initial value");

    let updated = "X".repeat(520);
    client
        .write_tag("LARGE_STRING", PlcValue::String(updated.clone()))
        .await
        .expect("fragmented write large string");

    let read_back = client
        .read_string_tag("LARGE_STRING")
        .await
        .expect("read back fragmented string");
    assert_eq!(read_back, updated);
}

#[tokio::test]
async fn simulated_plc_large_udt_read_reassembles_fragments_byte_exact() {
    // Logix repeats the abbreviated type prefix in every Read Tag Fragmented reply
    // and counts the request offset in data bytes (captured on a CompactLogix 5380).
    // A 1308-byte structure spans three fragments; position-encoded bytes expose any
    // duplicated prefix or skipped data at the 492-byte fragment boundaries.
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");

    let before = sim.send_rr_count();
    let value = client.read_tag("LARGE_UDT").await.expect("read large UDT");
    let round_trips = sim.send_rr_count() - before;

    let PlcValue::Udt(udt) = value else {
        panic!("expected a UDT value, got {value:?}");
    };
    let mut expected = 0xC1AFu16.to_le_bytes().to_vec();
    expected.extend((0..1308usize).map(|index| (index % 251) as u8));
    assert_eq!(udt.data.len(), expected.len(), "reassembled length");
    let first_mismatch = udt
        .data
        .iter()
        .zip(expected.iter())
        .position(|(actual, wanted)| actual != wanted);
    assert_eq!(first_mismatch, None, "reassembled bytes differ");
    // One plain Read Tag answered 0x06 without data, then three fragments.
    assert_eq!(round_trips, 4, "CIP round trips for one large UDT read");
}

#[tokio::test]
async fn large_structure_reads_skip_the_dry_read_tag_after_the_first() {
    // The first read learns from the data-less 0x06 reply that the tag needs
    // Read Tag Fragmented; later reads go straight to 0x52 (3 fragments).
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");

    let mut expected = 0xC1AFu16.to_le_bytes().to_vec();
    expected.extend((0..1308usize).map(|index| (index % 251) as u8));
    let mut trips = Vec::new();
    for _ in 0..3 {
        let before = sim.send_rr_count();
        let value = client.read_tag("LARGE_UDT").await.expect("read large UDT");
        trips.push(sim.send_rr_count() - before);
        let PlcValue::Udt(udt) = value else {
            panic!("expected a UDT value");
        };
        assert!(udt.data == expected, "byte-exact on every read");
    }
    assert_eq!(trips, vec![4, 3, 3]);

    client.refresh_schema().await;
    let before = sim.send_rr_count();
    client
        .read_tag("LARGE_UDT")
        .await
        .expect("read after refresh");
    assert_eq!(
        sim.send_rr_count() - before,
        4,
        "refresh forgets large tags"
    );
}

#[tokio::test]
async fn remembered_large_tag_that_disappears_fails_like_an_unknown_tag() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    let unknown = client
        .read_tag("NO_SUCH_TAG")
        .await
        .expect_err("unknown tag")
        .to_string();
    client.read_tag("LARGE_UDT").await.expect("learn large tag");

    sim.remove_tag("LARGE_UDT");
    let missing = client
        .read_tag("LARGE_UDT")
        .await
        .expect_err("removed tag")
        .to_string();
    assert_eq!(
        missing.replace("LARGE_UDT", "NO_SUCH_TAG"),
        unknown,
        "same error as a tag that was never remembered"
    );
}

#[tokio::test]
async fn remembered_large_tag_that_shrank_reads_correctly_and_is_forgotten() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    client.read_tag("LARGE_UDT").await.expect("learn large tag");

    sim.replace_with_structure("LARGE_UDT", 0x1234, vec![7, 8, 9, 10]);
    let mut trips = Vec::new();
    for _ in 0..2 {
        let before = sim.send_rr_count();
        let value = client.read_tag("LARGE_UDT").await.expect("read small UDT");
        trips.push(sim.send_rr_count() - before);
        let PlcValue::Udt(udt) = value else {
            panic!("expected a UDT value");
        };
        assert_eq!(udt.data, vec![0x34, 0x12, 7, 8, 9, 10]);
    }
    // One Read Tag Fragmented that completes at once, then plain Read Tag again.
    assert_eq!(trips, vec![1, 1]);
    assert_eq!(sim.read_count("LARGE_UDT"), 4 + 1 + 1);
}

#[tokio::test]
async fn remembered_large_tag_that_became_a_bool_array_reads_like_a_plain_read() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    client.read_tag("LARGE_UDT").await.expect("learn large tag");
    sim.replace_with_bool_array("LARGE_UDT", (0..32).map(|index| index == 1));

    let remembered = client.read_tag("LARGE_UDT").await.expect("first read");
    let mut fresh = EipClient::connect(&addr).await.expect("connect");
    let plain = fresh.read_tag("LARGE_UDT").await.expect("plain read");
    assert_eq!(remembered, plain);
}

#[tokio::test]
async fn malformed_later_fragment_fails_the_read_instead_of_returning_shifted_data() {
    // The reassembled length cannot reveal a misplaced fragment, so anything
    // but the expected type prefix must fail the read, and an empty partial
    // fragment must not loop forever.
    for (fault, expected) in [
        (LaterFragmentFault::ChangedPrefix, "changed type prefix"),
        (LaterFragmentFault::MissingPrefix, "changed type prefix"),
        (LaterFragmentFault::EmptyPartial, "empty partial fragment"),
    ] {
        let sim = SimulatedPlc::start_with_behavior(SimBehavior {
            later_fragment_fault: Some(fault),
            ..SimBehavior::default()
        })
        .await;
        let mut client = EipClient::connect(&format!("{}", sim.address))
            .await
            .expect("connect");

        let before = sim.send_rr_count();
        let error = client
            .read_tag("LARGE_UDT")
            .await
            .expect_err("a malformed fragment must fail the read");
        assert!(
            matches!(&error, EtherNetIpError::Protocol(message)
                if message.contains(expected) && message.contains("offset 492")),
            "{fault:?}: {error}"
        );
        assert_eq!(
            sim.send_rr_count() - before,
            3,
            "plain read, first fragment, malformed fragment: {fault:?}"
        );
        // The session is still usable.
        client.read_tag("DINT_TAG").await.expect("next read");
    }
}

#[tokio::test]
async fn simulated_plc_batch_string_write_read_round_trip() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");

    let writes = vec![
        ("STRING_TAG", PlcValue::String("Batch Updated".to_string())),
        ("DINT_TAG", PlcValue::Dint(2468)),
    ];
    let write_results = client.write_tags_batch(&writes).await.expect("batch write");
    assert_eq!(write_results.len(), 2);
    for (tag, result) in write_results {
        result.unwrap_or_else(|err| panic!("{tag} batch write failed: {err:?}"));
    }

    let reads = client
        .read_tags_batch(&["STRING_TAG", "DINT_TAG"])
        .await
        .expect("batch read");
    assert_eq!(reads.len(), 2);
    assert_eq!(
        reads[0].1.as_ref().expect("STRING read"),
        &PlcValue::String("Batch Updated".to_string())
    );
    assert_eq!(
        reads[1].1.as_ref().expect("DINT read"),
        &PlcValue::Dint(2468)
    );
}

#[tokio::test]
#[expect(deprecated, reason = "CODEX-AP pins retired compatibility APIs")]
async fn retired_string_apis_return_unsupported_without_network_write() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");

    for result in [
        client.write_string("STRING_TAG", "value").await,
        client
            .write_ab_string_components("STRING_TAG", "value")
            .await,
        client.write_ab_string_udt("STRING_TAG", "value").await,
        client.write_string_connected("STRING_TAG", "value").await,
        client.write_string_unconnected("STRING_TAG", "value").await,
    ] {
        assert!(matches!(
            result,
            Err(EtherNetIpError::Unsupported { reason, .. })
                if reason.contains("write_tag")
        ));
    }

    client
        .write_tag("STRING_TAG", PlcValue::String("value".to_string()))
        .await
        .expect("maintained STRING path should still work");
}

#[tokio::test]
#[expect(deprecated, reason = "CODEX-AP pins retired offset APIs")]
async fn retired_udt_offset_apis_return_unsupported() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");

    let read = client
        .read_udt_member_by_offset("UDT_TAG", 0, 4, 0x00C4)
        .await;
    assert!(matches!(
        read,
        Err(EtherNetIpError::Unsupported { api, reason })
            if api == "read_udt_member_by_offset" && reason.contains("CIP reply envelope")
    ));

    let write = client
        .write_udt_member_by_offset("UDT_TAG", 0, 4, 0x00C4, PlcValue::Dint(1))
        .await;
    assert!(matches!(
        write,
        Err(EtherNetIpError::Unsupported { api, reason })
            if api == "write_udt_member_by_offset" && reason.contains("envelope bytes")
    ));
}

#[tokio::test]
async fn simulated_plc_read_write_dint_array_element() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");

    let initial = client.read_tag("DINT_ARRAY[1]").await.expect("read");
    assert_eq!(initial, PlcValue::Dint(20));

    client
        .write_tag("DINT_ARRAY[1]", PlcValue::Dint(55))
        .await
        .expect("write");

    let updated = client.read_tag("DINT_ARRAY[1]").await.expect("read");
    assert_eq!(updated, PlcValue::Dint(55));
}

#[tokio::test]
async fn array_element_write_of_another_type_is_refused() {
    for value in [PlcValue::Real(1.0), PlcValue::Lint((1 << 32) + 6)] {
        let sim = SimulatedPlc::start().await;
        let addr = format!("{}", sim.address);
        let mut client = EipClient::connect(&addr).await.expect("connect");

        let error = client
            .write_tag("DINT_ARRAY[1]", value.clone())
            .await
            .expect_err("the array stores DINT elements");
        assert!(error.to_string().contains("0x2107"), "{value:?}: {error}");

        for (index, stored) in [(1, 20), (2, 30)] {
            assert_eq!(
                client
                    .read_tag(&format!("DINT_ARRAY[{index}]"))
                    .await
                    .expect("read"),
                PlcValue::Dint(stored),
                "{value:?} must leave element {index} unchanged"
            );
        }
    }
}

#[tokio::test]
async fn array_element_write_needs_no_read() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");

    for value in [55, 56] {
        client
            .write_tag("DINT_ARRAY[1]", PlcValue::Dint(value))
            .await
            .expect("write");
    }

    assert_eq!(sim.write_count("DINT_ARRAY"), 2);
    assert_eq!(sim.read_count("DINT_ARRAY"), 0);
}

#[tokio::test]
async fn bool_array_element_write_probes_the_array_once() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");

    for index in [5, 35] {
        client
            .write_tag(&format!("BOOL_ARRAY[{index}]"), PlcValue::Bool(true))
            .await
            .expect("write");
    }

    // One type probe, then one DWORD read for each write.
    assert_eq!(sim.read_count("BOOL_ARRAY"), 3);
}

#[tokio::test]
async fn array_element_write_accepts_the_other_signedness() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");

    client
        .write_tag("DINT_ARRAY[1]", PlcValue::Udint(4_000_000_000))
        .await
        .expect("same width, other signedness");

    assert_eq!(
        client.read_tag("DINT_ARRAY[1]").await.expect("read"),
        PlcValue::Dint(4_000_000_000_u32 as i32)
    );
}

#[tokio::test]
async fn non_bool_write_to_a_bool_array_element_is_refused() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");

    let before = client.read_tag("BOOL_ARRAY[1]").await.expect("read");
    client
        .write_tag("BOOL_ARRAY[1]", PlcValue::Dint(-1))
        .await
        .expect_err("a BOOL array element only takes a BOOL");

    assert_eq!(
        client.read_tag("BOOL_ARRAY[1]").await.expect("read"),
        before
    );
    assert_eq!(
        client.read_tag("BOOL_ARRAY[32]").await.expect("read"),
        PlcValue::Bool(false)
    );
}

#[tokio::test]
async fn bool_write_follows_an_array_that_became_a_bool_array() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");

    client
        .read_tag("DINT_ARRAY[1]")
        .await
        .expect("cache as DINT");
    sim.replace_with_bool_array("DINT_ARRAY", [false; 64]);

    client
        .write_tag("DINT_ARRAY[33]", PlcValue::Bool(true))
        .await
        .expect("write");

    assert_eq!(
        client.read_tag("DINT_ARRAY[33]").await.expect("read"),
        PlcValue::Bool(true)
    );
}

#[tokio::test]
async fn simulated_plc_write_array_element_member_preserves_member_suffix() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");

    assert_eq!(
        client
            .read_tag("UDT_ARRAY[3].DINT_MEMBER")
            .await
            .expect("initial read"),
        PlcValue::Dint(30)
    );

    client
        .write_tag("UDT_ARRAY[3].DINT_MEMBER", PlcValue::Dint(77))
        .await
        .expect("write member");

    assert_eq!(
        client
            .read_tag("UDT_ARRAY[3].DINT_MEMBER")
            .await
            .expect("updated read"),
        PlcValue::Dint(77)
    );
}

#[tokio::test]
async fn simulated_plc_bool_array_cross_dword_read_write() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");

    for (index, expected) in [(0, true), (31, false), (32, false), (33, true), (63, true)] {
        let value = client
            .read_tag(&format!("BOOL_ARRAY[{index}]"))
            .await
            .expect("read bool array element");
        assert_eq!(value, PlcValue::Bool(expected), "index {index}");
    }

    client
        .write_tag("BOOL_ARRAY[5]", PlcValue::Bool(true))
        .await
        .expect("write BOOL_ARRAY[5]");
    client
        .write_tag("BOOL_ARRAY[35]", PlcValue::Bool(false))
        .await
        .expect("write BOOL_ARRAY[35]");
    client
        .write_tag("BOOL_ARRAY[63]", PlcValue::Bool(false))
        .await
        .expect("write BOOL_ARRAY[63]");

    assert_eq!(
        client.read_tag("BOOL_ARRAY[5]").await.expect("read [5]"),
        PlcValue::Bool(true)
    );
    assert_eq!(
        client.read_tag("BOOL_ARRAY[35]").await.expect("read [35]"),
        PlcValue::Bool(false)
    );
    assert_eq!(
        client.read_tag("BOOL_ARRAY[63]").await.expect("read [63]"),
        PlcValue::Bool(false)
    );
}

#[tokio::test]
async fn simulated_plc_batch_bool_array_cross_dword_read_write() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");

    let writes = vec![
        ("BOOL_ARRAY[5]", PlcValue::Bool(true)),
        ("BOOL_ARRAY[35]", PlcValue::Bool(false)),
        ("BOOL_ARRAY[63]", PlcValue::Bool(false)),
    ];
    let write_results = client.write_tags_batch(&writes).await.expect("batch write");
    assert_eq!(write_results.len(), 3);
    for (tag, result) in write_results {
        result.unwrap_or_else(|err| panic!("{tag} batch write failed: {err:?}"));
    }

    // BOOL_ARRAY[35] shares bit position 3 with BOOL_ARRAY[3], but lives in
    // DWORD[1]. Writing [35] must not alias back onto DWORD[0].
    assert_eq!(
        client.read_tag("BOOL_ARRAY[3]").await.expect("read [3]"),
        PlcValue::Bool(true)
    );

    let reads = client
        .read_tags_batch(&["BOOL_ARRAY[5]", "BOOL_ARRAY[35]", "BOOL_ARRAY[63]"])
        .await
        .expect("batch read");

    assert_eq!(reads.len(), 3);
    assert_eq!(
        reads[0].1.as_ref().expect("BOOL_ARRAY[5] read"),
        &PlcValue::Bool(true)
    );
    assert_eq!(
        reads[1].1.as_ref().expect("BOOL_ARRAY[35] read"),
        &PlcValue::Bool(false)
    );
    assert_eq!(
        reads[2].1.as_ref().expect("BOOL_ARRAY[63] read"),
        &PlcValue::Bool(false)
    );
}

#[tokio::test]
async fn bool_array_dword_index_uses_element_segment() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let client = EipClient::connect(&addr).await.expect("connect");

    let request = client.build_read_array_request("BOOL_ARRAY", 1, 1);
    assert!(
        request.windows(2).any(|window| window == [0x28, 0x01]),
        "expected DWORD[1] 8-bit element segment in request: {request:02X?}"
    );
}

#[tokio::test]
async fn simulated_plc_nested_bool_array_element_read_write() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");

    for (index, expected) in [
        (0, true),
        (1, false),
        (31, false),
        (32, false),
        (33, true),
        (63, true),
    ] {
        let value = client
            .read_tag(&format!("UDT_ARRAY[3].BOOL_NESTED[{index}]"))
            .await
            .expect("read nested bool array element");
        assert_eq!(value, PlcValue::Bool(expected), "index {index}");
    }

    assert!(matches!(
        client
            .read_tag("UDT_ARRAY[3].BOOL_NESTED[0]")
            .await
            .expect("read nested bit 0"),
        PlcValue::Bool(_)
    ));

    client
        .write_tag("UDT_ARRAY[3].BOOL_NESTED[5]", PlcValue::Bool(true))
        .await
        .expect("write nested [5]");
    client
        .write_tag("UDT_ARRAY[3].BOOL_NESTED[35]", PlcValue::Bool(false))
        .await
        .expect("write nested [35]");
    client
        .write_tag("UDT_ARRAY[3].BOOL_NESTED[63]", PlcValue::Bool(false))
        .await
        .expect("write nested [63]");

    assert_eq!(
        client
            .read_tag("UDT_ARRAY[3].BOOL_NESTED[5]")
            .await
            .expect("read nested [5]"),
        PlcValue::Bool(true)
    );
    assert_eq!(
        client
            .read_tag("UDT_ARRAY[3].BOOL_NESTED[35]")
            .await
            .expect("read nested [35]"),
        PlcValue::Bool(false)
    );
    assert_eq!(
        client
            .read_tag("UDT_ARRAY[3].BOOL_NESTED[63]")
            .await
            .expect("read nested [63]"),
        PlcValue::Bool(false)
    );
}

#[tokio::test]
async fn simulated_plc_read_array_range_dint() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");
    let values = client
        .read_array_range("DINT_ARRAY", 0, 10)
        .await
        .expect("read range");

    assert_eq!(
        values,
        vec![
            PlcValue::Dint(10),
            PlcValue::Dint(20),
            PlcValue::Dint(30),
            PlcValue::Dint(40),
            PlcValue::Dint(50),
            PlcValue::Dint(60),
            PlcValue::Dint(70),
            PlcValue::Dint(80),
            PlcValue::Dint(90),
            PlcValue::Dint(100),
        ]
    );
}

#[tokio::test]
async fn simulated_plc_read_array_range_real() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");
    let values = client
        .read_array_range("REAL_ARRAY", 0, 10)
        .await
        .expect("read range");

    assert_eq!(
        values,
        vec![
            PlcValue::Real(1.5),
            PlcValue::Real(2.5),
            PlcValue::Real(3.5),
            PlcValue::Real(4.5),
            PlcValue::Real(5.5),
            PlcValue::Real(6.5),
            PlcValue::Real(7.5),
            PlcValue::Real(8.5),
            PlcValue::Real(9.5),
            PlcValue::Real(10.5),
        ]
    );
}

#[tokio::test]
async fn simulated_plc_read_array_range_uses_one_round_trip_when_it_fits() {
    // The element type comes back in the reply, so no separate type probe is sent,
    // and 40 data bytes fit in one reply.
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");
    let before = sim.send_rr_count();
    let values = client
        .read_array_range("DINT_ARRAY", 0, 10)
        .await
        .expect("read range");
    let round_trips = sim.send_rr_count() - before;

    assert_eq!(values.len(), 10);
    assert_eq!(values[9], PlcValue::Dint(100));
    assert_eq!(round_trips, 1, "CIP round trips for a 10-DINT range");
}

#[tokio::test]
async fn simulated_plc_read_array_range_spans_fragments_from_offset_start() {
    // 150 REALs from index 10 are 600 data bytes: one 492-byte fragment plus one
    // 108-byte fragment, each repeating the 2-byte REAL type prefix.
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");
    let before = sim.send_rr_count();
    let values = client
        .read_array_range("LARGE_REAL_ARRAY", 10, 150)
        .await
        .expect("read range");
    let round_trips = sim.send_rr_count() - before;

    let expected: Vec<PlcValue> = (10..160)
        .map(|index| PlcValue::Real(index as f32 * 0.5))
        .collect();
    assert_eq!(values, expected);
    assert_eq!(round_trips, 2, "CIP round trips for a 600-byte range");
}

#[tokio::test]
async fn simulated_plc_fragmented_reads_fall_back_without_route_path() {
    // Without a route path a CompactLogix 5380 refuses the Unconnected Send with
    // 0xD2 status 0x01, and the client retries the request directly. Read Tag
    // Fragmented replies share the 0xD2 service code, so only a genuine fragment
    // (status 0x00 or 0x06) may skip that fallback.
    let sim = SimulatedPlc::start_with_behavior(SimBehavior {
        reject_unrouted_unconnected_send: true,
        ..SimBehavior::default()
    })
    .await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");
    let values = client
        .read_array_range("LARGE_REAL_ARRAY", 10, 150)
        .await
        .expect("range read without route path");
    assert_eq!(values.len(), 150);
    assert_eq!(values[149], PlcValue::Real(159.0 * 0.5));

    let PlcValue::Udt(udt) = client
        .read_tag("LARGE_UDT")
        .await
        .expect("large UDT read without route path")
    else {
        panic!("expected a UDT value");
    };
    assert_eq!(udt.data.len(), 2 + 1308);
}

#[tokio::test]
async fn fragmented_read_error_without_route_is_sent_once() {
    // This simulator accepts unrouted Unconnected Sends, so a 0xD2 reply with
    // an error status is the read's own error, not a refused route.
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");

    let before = sim.send_rr_count();
    let error = client
        .read_array_range("NO_SUCH_ARRAY", 0, 4)
        .await
        .expect_err("unknown array");
    assert_eq!(sim.send_rr_count() - before, 1, "{error}");
}

#[tokio::test]
async fn declared_array_kinds_skip_the_first_read_probe() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    client.declare_array_kind("DINT_ARRAY", ArrayKind::Ordinary);
    client.declare_array_kind("BOOL_ARRAY", ArrayKind::PackedBool);

    let before = sim.send_rr_count();
    let dint = client.read_tag("DINT_ARRAY[4]").await.expect("read DINT");
    let dint_trips = sim.send_rr_count() - before;
    let before = sim.send_rr_count();
    // BOOL_ARRAY[i] is true when i % 3 == 0; index 33 lives in the second DWORD.
    let flag = client.read_tag("BOOL_ARRAY[33]").await.expect("read BOOL");
    let bool_trips = sim.send_rr_count() - before;
    let before = sim.send_rr_count();
    let real = client.read_tag("REAL_ARRAY[2]").await.expect("read REAL");
    let undeclared_trips = sim.send_rr_count() - before;

    assert_eq!(dint, PlcValue::Dint(50));
    assert_eq!(flag, PlcValue::Bool(true));
    assert_eq!(real, PlcValue::Real(3.5));
    assert_eq!(dint_trips, 1, "declared ordinary array: no probe");
    assert_eq!(bool_trips, 1, "declared packed BOOL array: no probe");
    assert_eq!(undeclared_trips, 2, "undeclared array still probes once");
}

#[tokio::test]
async fn wrong_array_kind_declaration_is_detected_and_read_correctly() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    client.declare_array_kind("DINT_ARRAY", ArrayKind::PackedBool);
    client.declare_array_kind("BOOL_ARRAY", ArrayKind::Ordinary);

    assert_eq!(
        client.read_tag("DINT_ARRAY[4]").await.expect("read DINT"),
        PlcValue::Dint(50)
    );
    assert_eq!(
        client.read_tag("BOOL_ARRAY[34]").await.expect("read BOOL"),
        PlcValue::Bool(false)
    );
    assert_eq!(
        client.read_tag("BOOL_ARRAY[36]").await.expect("read BOOL"),
        PlcValue::Bool(true)
    );
    let metrics = client.schema_cache_metrics();
    assert_eq!(metrics.datatype_contradictions, 2);
    assert_eq!(metrics.successful_read_recoveries, 2);
}

#[tokio::test]
async fn wrong_array_kind_declarations_never_yield_wrong_batch_values() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    client.declare_array_kind("DINT_ARRAY", ArrayKind::PackedBool);
    client.declare_array_kind("BOOL_ARRAY", ArrayKind::Ordinary);

    let operations: Vec<BatchOperation> = ["DINT_ARRAY[4]", "BOOL_ARRAY[34]", "BOOL_ARRAY[36]"]
        .iter()
        .map(|tag_name| BatchOperation::Read {
            tag_name: tag_name.to_string(),
        })
        .collect();
    let expected = [
        PlcValue::Dint(50),
        PlcValue::Bool(false),
        PlcValue::Bool(true),
    ];
    for pass in 0..2 {
        let results = client.execute_batch(&operations).await.expect("batch");
        for (result, expected) in results.iter().zip(&expected) {
            match &result.result {
                Ok(Some(value)) => assert_eq!(value, expected, "pass {pass}: {result:?}"),
                other => panic!("pass {pass}: expected {expected:?}, got {other:?}"),
            }
        }
    }
}

#[tokio::test]
async fn write_tag_ignores_a_wrong_array_kind_declaration() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    client.declare_array_kind("BOOL_ARRAY", ArrayKind::Ordinary);

    let before = sim.send_rr_count();
    client
        .write_tag("BOOL_ARRAY[4]", PlcValue::Bool(true))
        .await
        .expect("write");
    // An ordinary kind is confirmed with the controller before a BOOL write:
    // probe, DWORD read, DWORD write, and no failed element write first.
    // (Nested paths such as `Udt[0].Bits[3]` take a separate guarded branch
    // that the simulator has no tag for.)
    assert_eq!(sim.send_rr_count() - before, 3);

    client.refresh_schema().await;
    for (index, expected) in [(3, true), (4, true), (5, false), (6, true)] {
        assert_eq!(
            client
                .read_tag(&format!("BOOL_ARRAY[{index}]"))
                .await
                .expect("read back"),
            PlcValue::Bool(expected),
            "BOOL_ARRAY[{index}]"
        );
    }
}

#[tokio::test]
async fn bool_write_under_a_packed_declaration_only_reads_the_dword() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    client.declare_array_kind("BOOL_ARRAY", ArrayKind::PackedBool);

    client
        .write_tag("BOOL_ARRAY[4]", PlcValue::Bool(true))
        .await
        .expect("write");

    assert_eq!(sim.read_count("BOOL_ARRAY"), 1, "no separate type probe");
    assert_eq!(
        client.read_tag("BOOL_ARRAY[4]").await.expect("read"),
        PlcValue::Bool(true)
    );
}

#[tokio::test]
async fn bool_write_under_a_wrong_packed_declaration_changes_nothing() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");

    for batched in [false, true] {
        client.refresh_schema().await;
        client.declare_array_kind("DINT_ARRAY", ArrayKind::PackedBool);
        let before = client
            .read_array_range("DINT_ARRAY", 0, 10)
            .await
            .expect("read");

        let refused = if batched {
            let results = client
                .execute_batch(&[BatchOperation::Write {
                    tag_name: "DINT_ARRAY[1]".to_string(),
                    value: PlcValue::Bool(true),
                }])
                .await
                .expect("batch");
            results[0].result.is_err()
        } else {
            client
                .write_tag("DINT_ARRAY[1]", PlcValue::Bool(true))
                .await
                .is_err()
        };

        assert!(refused, "a DINT element does not take a BOOL ({batched})");
        assert_eq!(
            client
                .read_array_range("DINT_ARRAY", 0, 10)
                .await
                .expect("read"),
            before,
            "batched={batched}"
        );
    }
}

#[tokio::test]
async fn declared_array_kinds_let_a_cold_batch_skip_probes() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    client.declare_array_kind("DINT_ARRAY", ArrayKind::Ordinary);
    client.declare_array_kind("BOOL_ARRAY", ArrayKind::PackedBool);
    client.declare_array_kind("REAL_ARRAY", ArrayKind::Ordinary);

    let operations: Vec<BatchOperation> = ["DINT_ARRAY[1]", "BOOL_ARRAY[3]", "REAL_ARRAY[0]"]
        .iter()
        .map(|tag_name| BatchOperation::Read {
            tag_name: tag_name.to_string(),
        })
        .collect();
    let before = sim.send_rr_count();
    let results = client.execute_batch(&operations).await.expect("batch");
    let round_trips = sim.send_rr_count() - before;

    let values: Vec<PlcValue> = results
        .into_iter()
        .map(|result| result.result.expect("batch read").expect("value"))
        .collect();
    assert_eq!(
        values,
        vec![
            PlcValue::Dint(20),
            PlcValue::Bool(true),
            PlcValue::Real(1.5)
        ]
    );
    assert_eq!(round_trips, 1, "one Multiple Service Packet, no probes");
}

#[tokio::test]
async fn batch_bool_write_ignores_a_wrong_array_kind_declaration() {
    // A packed BOOL array declared as ordinary must still be written as a bit of
    // its DWORD: a BOOL write confirms an ordinary kind with the controller.
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    client.declare_array_kind("BOOL_ARRAY", ArrayKind::Ordinary);

    let before = sim.send_rr_count();
    let results = client
        .execute_batch(&[BatchOperation::Write {
            tag_name: "BOOL_ARRAY[4]".to_string(),
            value: PlcValue::Bool(true),
        }])
        .await
        .expect("batch write");
    let round_trips = sim.send_rr_count() - before;
    assert!(results[0].result.is_ok(), "write result: {:?}", results[0]);
    // Kind probe, then the DWORD read of the read-modify-write, then the packet.
    assert_eq!(round_trips, 3, "the write confirmed the kind with a probe");

    client.refresh_schema().await;
    for (index, expected) in [(3, true), (4, true), (5, false), (6, true)] {
        assert_eq!(
            client
                .read_tag(&format!("BOOL_ARRAY[{index}]"))
                .await
                .expect("read back"),
            PlcValue::Bool(expected),
            "BOOL_ARRAY[{index}]"
        );
    }
}

#[tokio::test]
async fn refresh_schema_clears_array_kind_declarations() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    client.declare_array_kind("DINT_ARRAY", ArrayKind::Ordinary);
    client.refresh_schema().await;

    let before = sim.send_rr_count();
    client.read_tag("DINT_ARRAY[4]").await.expect("read");
    assert_eq!(sim.send_rr_count() - before, 2, "probe again after refresh");
}

#[tokio::test]
async fn wrong_ordinary_declaration_recovers_on_an_index_past_the_dword_count() {
    // BOOL_ARRAY has 64 elements, i.e. 2 DWORDs. Read as an ordinary array,
    // element 39 is past the end and the controller answers 0x05.
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    client.declare_array_kind("BOOL_ARRAY", ArrayKind::Ordinary);

    for _ in 0..2 {
        assert_eq!(
            client.read_tag("BOOL_ARRAY[39]").await.expect("read"),
            PlcValue::Bool(true)
        );
    }
    let metrics = client.schema_cache_metrics();
    assert_eq!(metrics.datatype_contradictions, 1);
    assert_eq!(metrics.successful_read_recoveries, 1);
}

#[tokio::test]
async fn nested_bool_write_ignores_a_wrong_array_kind_declaration() {
    // UDT_ARRAY[3].BOOL_NESTED[i] starts true when i % 3 == 0.
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    client.declare_array_kind("UDT_ARRAY[3].BOOL_NESTED", ArrayKind::Ordinary);

    let before = sim.send_rr_count();
    client
        .write_tag("UDT_ARRAY[3].BOOL_NESTED[4]", PlcValue::Bool(true))
        .await
        .expect("nested write");
    // Kind probe despite the declaration, DWORD read, DWORD write.
    assert_eq!(sim.send_rr_count() - before, 3);

    client.refresh_schema().await;
    for (index, expected) in [(3, true), (4, true), (5, false), (6, true)] {
        assert_eq!(
            client
                .read_tag(&format!("UDT_ARRAY[3].BOOL_NESTED[{index}]"))
                .await
                .expect("read back"),
            PlcValue::Bool(expected),
            "BOOL_NESTED[{index}]"
        );
    }
}

#[tokio::test]
async fn wrong_packed_bool_declaration_recovers_when_the_dword_read_fails() {
    // Declared packed BOOL, DINT_ARRAY[4] is read as DWORD 0. The simulator
    // refuses that first read (0x04), as a controller can refuse a DWORD read
    // on an array that is not packed BOOL; the read must re-probe, not fail.
    let sim = SimulatedPlc::start_with_behavior(SimBehavior {
        fail_read_once_on_counts: vec![("DINT_ARRAY".to_string(), 1)],
        ..SimBehavior::default()
    })
    .await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    client.declare_array_kind("DINT_ARRAY", ArrayKind::PackedBool);

    let value = client.read_tag("DINT_ARRAY[4]").await.expect("read");
    let mut fresh = EipClient::connect(&addr).await.expect("connect");
    assert_eq!(
        value,
        fresh.read_tag("DINT_ARRAY[4]").await.expect("plain read")
    );
    assert_eq!(client.schema_cache_metrics().successful_read_recoveries, 1);
}

#[tokio::test]
async fn dint_bit_write_keeps_a_bit_the_program_sets_meanwhile() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    let start = sim.dint_value("DINT_TAG").expect("DINT_TAG");
    // The program sets bit 20 right after the client's type-check read.
    sim.set_bit_after_read("DINT_TAG", 0, 20);

    client
        .write_tag("DINT_TAG.3", PlcValue::Bool(true))
        .await
        .expect("bit write");

    assert_eq!(
        sim.dint_value("DINT_TAG"),
        Some(start | (1 << 20) | (1 << 3))
    );
}

#[tokio::test]
async fn bool_array_element_write_keeps_a_bit_the_program_sets_meanwhile() {
    // BOOL_ARRAY[i] starts true when i % 3 == 0, so element 2 starts false.
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    // Skip the kind probe; fire after the read of the element's DWORD.
    sim.set_bit_after_read("BOOL_ARRAY", 1, 2);

    client
        .write_tag("BOOL_ARRAY[4]", PlcValue::Bool(true))
        .await
        .expect("element write");

    client.refresh_schema().await;
    for (index, expected) in [(2, true), (3, true), (4, true), (5, false)] {
        assert_eq!(
            client
                .read_tag(&format!("BOOL_ARRAY[{index}]"))
                .await
                .expect("read back"),
            PlcValue::Bool(expected),
            "BOOL_ARRAY[{index}]"
        );
    }
}

#[tokio::test]
async fn bit_write_to_a_dint_array_element_changes_only_that_bit() {
    // DINT_ARRAY[i] = (i + 1) * 10, so element 2 is 30 (0b11110).
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");

    client
        .write_tag("DINT_ARRAY[2].0", PlcValue::Bool(true))
        .await
        .expect("set bit");
    client
        .write_tag("DINT_ARRAY[2].4", PlcValue::Bool(false))
        .await
        .expect("clear bit");

    client.refresh_schema().await;
    for (index, expected) in [(1, 20), (2, (30 | 1) & !16), (3, 40)] {
        assert_eq!(
            client
                .read_tag(&format!("DINT_ARRAY[{index}]"))
                .await
                .expect("read back"),
            PlcValue::Dint(expected),
            "DINT_ARRAY[{index}]"
        );
    }
    assert_eq!(sim.write_count("DINT_ARRAY"), 2, "two masked writes");
}

#[tokio::test]
async fn dint_bit_write_on_a_real_is_refused_and_leaves_it_unchanged() {
    // A controller applies 0x4E masks to a REAL's bits, so the type check
    // must stay in front of the masked write.
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    sim.replace_with_real("DINT_TAG", 1.5);

    let error = client
        .write_tag("DINT_TAG.1", PlcValue::Bool(true))
        .await
        .expect_err("bit write on a REAL");
    assert!(
        matches!(error, EtherNetIpError::DataTypeMismatch { .. }),
        "{error:?}"
    );
    assert_eq!(
        client.read_tag("DINT_TAG").await.expect("read"),
        PlcValue::Real(1.5)
    );
}

#[tokio::test]
async fn bit_writes_fall_back_when_read_modify_write_is_unsupported() {
    let sim = SimulatedPlc::start_with_behavior(SimBehavior {
        reject_read_modify_write: true,
        ..SimBehavior::default()
    })
    .await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    let start = sim.dint_value("DINT_TAG").expect("DINT_TAG");

    let before = sim.send_rr_count();
    client
        .write_tag("DINT_TAG.3", PlcValue::Bool(true))
        .await
        .expect("first bit write");
    let first = sim.send_rr_count() - before;
    let before = sim.send_rr_count();
    client
        .write_tag("DINT_TAG.5", PlcValue::Bool(true))
        .await
        .expect("second bit write");
    let second = sim.send_rr_count() - before;
    client
        .write_tag("BOOL_ARRAY[4]", PlcValue::Bool(true))
        .await
        .expect("element write");

    assert_eq!(
        sim.dint_value("DINT_TAG"),
        Some(start | (1 << 3) | (1 << 5))
    );
    assert_eq!(
        client.read_tag("BOOL_ARRAY[4]").await.expect("read back"),
        PlcValue::Bool(true)
    );
    // Read, refused 0x4E, whole-word write; then the refusal is remembered.
    assert_eq!((first, second), (3, 2));
}

#[tokio::test]
async fn batch_stops_after_a_0x1e_packet_when_continue_on_error_is_off() {
    // The simulator answers a packet with a failed service with 0x1E, like a
    // CompactLogix 5380. With continue_on_error off, the packet fails as a
    // whole, as before, and the write packet that follows is not sent.
    let sim = SimulatedPlc::start().await;
    let mut client = batch_client(&sim, false).await;

    let result = client.execute_batch(&read_then_write_dint()).await;

    let error = result.expect_err("the 0x1E packet stops the batch");
    assert!(
        error.to_string().contains("0x1E"),
        "previous packet-level error: {error}"
    );
    assert_eq!(sim.write_count("DINT_TAG"), 0, "the write was not sent");
}

#[tokio::test]
async fn batch_continues_after_a_0x00_packet_with_an_embedded_error() {
    // A controller that keeps general status 0x00 when an embedded service
    // failed: the failed operation gets its own error and, as before, the
    // next packet still runs even with continue_on_error off.
    let sim = SimulatedPlc::start_with_behavior(SimBehavior {
        msp_general_status: Some(0x00),
        ..SimBehavior::default()
    })
    .await;
    let mut client = batch_client(&sim, false).await;

    let results = client
        .execute_batch(&read_then_write_dint())
        .await
        .expect("a 0x00 packet does not stop the batch");

    assert_eq!(results.len(), 2);
    assert!(results[0].result.is_err(), "{:?}", results[0].result);
    assert!(results[1].result.is_ok(), "{:?}", results[1].result);
    assert_eq!(sim.write_count("DINT_TAG"), 1, "the next packet ran");
    assert_eq!(
        client.read_tag("DINT_TAG").await.expect("read back"),
        PlcValue::Dint(4242)
    );
}

async fn batch_client(sim: &SimulatedPlc, continue_on_error: bool) -> EipClient {
    let mut client = EipClient::connect(&format!("{}", sim.address))
        .await
        .expect("connect");
    client.configure_batch_operations(BatchConfig {
        max_operations_per_packet: 1,
        continue_on_error,
        optimize_packet_packing: false,
        ..BatchConfig::default()
    });
    client
}

fn read_then_write_dint() -> [BatchOperation; 2] {
    [
        BatchOperation::Read {
            tag_name: "NO_SUCH_TAG".to_string(),
        },
        BatchOperation::Write {
            tag_name: "DINT_TAG".to_string(),
            value: PlcValue::Dint(4242),
        },
    ]
}

#[tokio::test]
async fn batch_gives_per_operation_results_for_a_0x00_packet_with_continue_on_error() {
    let sim = SimulatedPlc::start_with_behavior(SimBehavior {
        msp_general_status: Some(0x00),
        ..SimBehavior::default()
    })
    .await;
    let mut client = batch_client(&sim, true).await;

    let results = client
        .execute_batch(&read_then_write_dint())
        .await
        .expect("batch");

    assert_eq!(results.len(), 2);
    assert!(results[0].result.is_err(), "{:?}", results[0].result);
    assert!(results[1].result.is_ok(), "{:?}", results[1].result);
    assert_eq!(sim.write_count("DINT_TAG"), 1);
}

#[tokio::test]
async fn batch_fails_the_packet_on_another_general_status_with_continue_on_error() {
    // Any general status other than 0x00 and 0x1E fails every operation of
    // the packet; with continue_on_error the batch still goes on.
    let sim = SimulatedPlc::start_with_behavior(SimBehavior {
        msp_general_status: Some(0x08),
        ..SimBehavior::default()
    })
    .await;
    let mut client = batch_client(&sim, true).await;

    let results = client
        .execute_batch(&[
            BatchOperation::Read {
                tag_name: "DINT_TAG".to_string(),
            },
            BatchOperation::Read {
                tag_name: "REAL_TAG".to_string(),
            },
        ])
        .await
        .expect("batch");

    assert_eq!(results.len(), 2);
    for result in &results {
        let error = result.result.as_ref().expect_err("packet failure");
        assert!(error.to_string().contains("0x08"), "{error}");
    }
}

#[tokio::test]
async fn batch_stops_on_another_general_status_without_continue_on_error() {
    let sim = SimulatedPlc::start_with_behavior(SimBehavior {
        msp_general_status: Some(0x08),
        ..SimBehavior::default()
    })
    .await;
    let mut client = batch_client(&sim, false).await;

    let error = client
        .execute_batch(&[
            BatchOperation::Read {
                tag_name: "DINT_TAG".to_string(),
            },
            BatchOperation::Write {
                tag_name: "DINT_TAG".to_string(),
                value: PlcValue::Dint(4242),
            },
        ])
        .await
        .expect_err("the failed packet stops the batch");

    assert!(error.to_string().contains("0x08"), "{error}");
    assert_eq!(sim.write_count("DINT_TAG"), 0, "the write was not sent");
}

#[tokio::test]
async fn batch_string_write_failure_in_a_0x1e_packet_keeps_its_message_without_continue_on_error() {
    let sim = SimulatedPlc::start_with_behavior(SimBehavior {
        fail_write_tags: vec!["STRING_TAG".to_string()],
        ..SimBehavior::default()
    })
    .await;
    let mut client = batch_client(&sim, false).await;

    let error = client
        .execute_batch(&[BatchOperation::Write {
            tag_name: "STRING_TAG".to_string(),
            value: PlcValue::String("Rejected".to_string()),
        }])
        .await
        .expect_err("the 0x1E packet stops the batch");

    assert!(
        error.to_string().contains("batched STRING write failed"),
        "{error}"
    );
}

#[tokio::test]
async fn batch_string_write_failure_in_a_0x1e_packet_is_isolated_with_continue_on_error() {
    let sim = SimulatedPlc::start_with_behavior(SimBehavior {
        fail_write_tags: vec!["STRING_TAG".to_string()],
        ..SimBehavior::default()
    })
    .await;
    let mut client = batch_client(&sim, true).await;

    let results = client
        .execute_batch(&[
            BatchOperation::Write {
                tag_name: "STRING_TAG".to_string(),
                value: PlcValue::String("Rejected".to_string()),
            },
            BatchOperation::Write {
                tag_name: "DINT_TAG".to_string(),
                value: PlcValue::Dint(4242),
            },
        ])
        .await
        .expect("batch");

    assert_eq!(results.len(), 2);
    assert!(results[0].result.is_err(), "{:?}", results[0].result);
    assert!(results[1].result.is_ok(), "{:?}", results[1].result);
    assert_eq!(
        client.read_tag("DINT_TAG").await.expect("read back"),
        PlcValue::Dint(4242)
    );
}

#[tokio::test]
async fn batch_bool_writes_to_the_same_dword_all_land() {
    // BOOL_ARRAY[i] starts true when i % 3 == 0. Several bit writes in one batch
    // that share a packed DWORD must all take effect, not only the last one.
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");

    let writes = [
        (1, true),
        (2, true),
        (3, false),
        (4, true),
        (33, true),
        (36, false),
    ];
    let mut operations: Vec<BatchOperation> = writes
        .iter()
        .map(|&(index, value)| BatchOperation::Write {
            tag_name: format!("BOOL_ARRAY[{index}]"),
            value: PlcValue::Bool(value),
        })
        .collect();
    // An unrelated write in the middle must not make later bits forget earlier ones.
    operations.insert(
        2,
        BatchOperation::Write {
            tag_name: "DINT_TAG".to_string(),
            value: PlcValue::Dint(7),
        },
    );
    for result in client.execute_batch(&operations).await.expect("batch") {
        assert!(result.result.is_ok(), "{result:?}");
    }
    // Kind probe plus one DWORD read per distinct DWORD (2), not one per bit;
    // six writes (Read Modify Write Tag here; the whole-DWORD path is pinned by
    // whole_dword_batch_bool_writes_build_on_each_other).
    assert_eq!(sim.read_count("BOOL_ARRAY"), 3);
    assert_eq!(sim.write_count("BOOL_ARRAY"), 6);

    for index in 0..40u32 {
        let expected = writes
            .iter()
            .find(|&&(written, _)| written == index)
            .map_or(index % 3 == 0, |&(_, value)| value);
        assert_eq!(
            client
                .read_tag(&format!("BOOL_ARRAY[{index}]"))
                .await
                .expect("read back"),
            PlcValue::Bool(expected),
            "BOOL_ARRAY[{index}]"
        );
    }
}

#[tokio::test]
async fn batch_bool_writes_to_one_dword_combine_across_name_spellings() {
    // Logix names ignore case: BOOL_ARRAY and bool_array are one array, so
    // these whole-DWORD writes must build on each other. Bits 1, 2 and 4 start
    // false (BOOL_ARRAY[i] starts true when i % 3 == 0).
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");

    let operations: Vec<BatchOperation> = [("BOOL_ARRAY", 1), ("bool_array", 2), ("Bool_Array", 4)]
        .iter()
        .map(|(name, index)| BatchOperation::Write {
            tag_name: format!("{name}[{index}]"),
            value: PlcValue::Bool(true),
        })
        .collect();
    for result in client.execute_batch(&operations).await.expect("batch") {
        assert!(result.result.is_ok(), "{result:?}");
    }

    for index in 0..32u32 {
        let expected = index % 3 == 0 || [1, 2, 4].contains(&index);
        assert_eq!(
            client
                .read_tag(&format!("BOOL_ARRAY[{index}]"))
                .await
                .expect("read back"),
            PlcValue::Bool(expected),
            "BOOL_ARRAY[{index}]"
        );
    }
}

/// Runs one batch that sets packed BOOL bits to true, with the simulator
/// rejecting the writes of the `rejected` names (positions in `names`), and
/// checks every result against the bits read back afterwards. `names` are the
/// element paths of BOOL_ARRAY; every bit starts false.
///
/// Holds whatever general status the controller gives a packet with a failed
/// service: with continue_on_error off, a `0x1E` reply may stop the batch, and
/// then no rejected bit may be set either.
async fn check_bool_batch_with_rejections(
    names: &[&str],
    rejected: &[usize],
    extra: &[(usize, BatchOperation)],
) {
    let modes = [true, false]
        .into_iter()
        .flat_map(|read_modify_write| BOOL_BATCH_MODES.map(|mode| (read_modify_write, mode)));
    for (
        read_modify_write,
        (max_operations_per_packet, optimize_packet_packing, continue_on_error),
    ) in modes
    {
        let mode = format!(
            "rmw={read_modify_write} max_ops={max_operations_per_packet} \
             optimize={optimize_packet_packing} continue={continue_on_error}"
        );
        // Without Read Modify Write Tag, one bit write before the batch lets
        // the client learn it is refused; its whole-DWORD write counts once.
        let earlier_writes = usize::from(!read_modify_write);
        let sim = SimulatedPlc::start_with_behavior(SimBehavior {
            reject_read_modify_write: !read_modify_write,
            fail_write_once_on_counts: rejected
                .iter()
                .map(|position| ("BOOL_ARRAY".to_string(), position + 1 + earlier_writes))
                .collect(),
            ..SimBehavior::default()
        })
        .await;
        let mut client = EipClient::connect(&format!("{}", sim.address))
            .await
            .expect("connect");
        if !read_modify_write {
            client
                .write_tag("BOOL_ARRAY[10]", PlcValue::Bool(false))
                .await
                .expect("learn that Read Modify Write Tag is refused");
        }
        client.configure_batch_operations(BatchConfig {
            max_operations_per_packet,
            continue_on_error,
            optimize_packet_packing,
            ..BatchConfig::default()
        });
        for name in names {
            assert_eq!(
                client.read_tag(name).await.expect("start value"),
                PlcValue::Bool(false),
                "{name} starts false"
            );
        }

        let mut operations: Vec<BatchOperation> = names
            .iter()
            .map(|name| BatchOperation::Write {
                tag_name: (*name).to_string(),
                value: PlcValue::Bool(true),
            })
            .collect();
        for (position, operation) in extra {
            operations.insert(*position, operation.clone());
        }
        let outcome = client.execute_batch(&operations).await;

        let mut read_back = Vec::new();
        for name in names {
            read_back.push(client.read_tag(name).await.expect("read back") == PlcValue::Bool(true));
        }
        for position in rejected {
            assert!(
                !read_back[*position],
                "rejected bit {position} stays false, {mode}"
            );
        }
        match outcome {
            Ok(results) => {
                assert_eq!(results.len(), operations.len(), "{mode}");
                let accepted: Vec<bool> = results
                    .iter()
                    .filter(|result| {
                        matches!(
                            &result.operation,
                            BatchOperation::Write {
                                value: PlcValue::Bool(_),
                                ..
                            }
                        )
                    })
                    .map(|result| result.result.is_ok())
                    .collect();
                let expected: Vec<bool> = (0..names.len())
                    .map(|position| !rejected.contains(&position))
                    .collect();
                assert_eq!(accepted, expected, "{mode}");
                assert_eq!(read_back, accepted, "results match the controller, {mode}");
            }
            Err(error) => assert!(
                !continue_on_error,
                "only a batch without continue_on_error may stop: {error}, {mode}"
            ),
        }
    }
}

/// Every packing mode the batch can use for the same operations:
/// (max_operations_per_packet, optimize_packet_packing, continue_on_error).
const BOOL_BATCH_MODES: [(usize, bool, bool); 8] = [
    (1, false, true),
    (2, false, true),
    (1, true, true),
    (2, true, true),
    (1, false, false),
    (2, false, false),
    (1, true, false),
    (2, true, false),
];

#[tokio::test]
async fn rejected_bool_write_is_not_replayed_by_a_later_write_to_the_same_dword() {
    check_bool_batch_with_rejections(&["BOOL_ARRAY[1]", "BOOL_ARRAY[2]"], &[0], &[]).await;
}

#[tokio::test]
async fn bool_write_after_an_accepted_one_can_be_rejected_alone() {
    check_bool_batch_with_rejections(&["BOOL_ARRAY[1]", "BOOL_ARRAY[2]"], &[1], &[]).await;
}

#[tokio::test]
async fn rejected_middle_bool_write_is_not_replayed_by_the_next() {
    check_bool_batch_with_rejections(
        &["BOOL_ARRAY[1]", "BOOL_ARRAY[2]", "BOOL_ARRAY[4]"],
        &[1],
        &[],
    )
    .await;
}

#[tokio::test]
async fn rejected_bool_write_is_not_replayed_across_name_spellings() {
    check_bool_batch_with_rejections(
        &["bool_array[1]", "BOOL_ARRAY[2]", "Bool_Array[4]"],
        &[0],
        &[],
    )
    .await;
}

#[tokio::test]
async fn rejected_bool_write_is_not_replayed_across_other_operations() {
    // An unrelated write and a read of the same DWORD between the two bit
    // writes.
    check_bool_batch_with_rejections(
        &["BOOL_ARRAY[1]", "BOOL_ARRAY[2]"],
        &[0],
        &[
            (
                1,
                BatchOperation::Write {
                    tag_name: "DINT_TAG".to_string(),
                    value: PlcValue::Dint(7),
                },
            ),
            (
                2,
                BatchOperation::Read {
                    tag_name: "BOOL_ARRAY[1]".to_string(),
                },
            ),
        ],
    )
    .await;
}

/// Connects a client and teaches it that the controller refuses Read Modify
/// Write Tag, so packed BOOL writes take the whole-DWORD path.
async fn learn_read_modify_write_is_refused(sim: &SimulatedPlc) -> EipClient {
    let mut client = EipClient::connect(&format!("{}", sim.address))
        .await
        .expect("connect");
    client
        .write_tag("BOOL_ARRAY[10]", PlcValue::Bool(false))
        .await
        .expect("learn that Read Modify Write Tag is refused");
    client
}

#[tokio::test]
async fn unsent_dependent_bool_write_keeps_its_own_error_when_its_packet_fails() {
    // The second write depends on the rejected first one; its reread fails,
    // so it is never sent. Whether or not it would have shared a packet with
    // the DINT write, whose packet fails as a whole, it reports its own
    // reread failure, not the packet's error. Whole-DWORD path: with Read
    // Modify Write Tag no write depends on another.
    let probe = SimulatedPlc::start_with_behavior(SimBehavior {
        reject_read_modify_write: true,
        ..SimBehavior::default()
    })
    .await;
    learn_read_modify_write_is_refused(&probe).await;
    let earlier_reads = probe.read_count("BOOL_ARRAY");
    let earlier_writes = probe.write_count("BOOL_ARRAY");

    let mut unsent_errors = Vec::new();
    for max_operations_per_packet in [1, 2] {
        let sim = SimulatedPlc::start_with_behavior(SimBehavior {
            reject_read_modify_write: true,
            fail_write_once_on_counts: vec![("BOOL_ARRAY".to_string(), earlier_writes + 1)],
            fail_read_once_on_counts: vec![("BOOL_ARRAY".to_string(), earlier_reads + 2)],
            msp_general_status: Some(0x08),
            ..SimBehavior::default()
        })
        .await;
        let mut client = learn_read_modify_write_is_refused(&sim).await;
        client.configure_batch_operations(BatchConfig {
            max_operations_per_packet,
            continue_on_error: true,
            optimize_packet_packing: false,
            ..BatchConfig::default()
        });

        let results = client
            .execute_batch(&[
                BatchOperation::Write {
                    tag_name: "BOOL_ARRAY[1]".to_string(),
                    value: PlcValue::Bool(true),
                },
                BatchOperation::Write {
                    tag_name: "BOOL_ARRAY[2]".to_string(),
                    value: PlcValue::Bool(true),
                },
                BatchOperation::Write {
                    tag_name: "DINT_TAG".to_string(),
                    value: PlcValue::Dint(7),
                },
            ])
            .await
            .expect("batch");

        let mode = format!("max_ops={max_operations_per_packet}");
        assert_eq!(
            sim.write_count("BOOL_ARRAY") - earlier_writes,
            1,
            "one BOOL write sent, {mode}"
        );
        assert_eq!(sim.write_count("DINT_TAG"), 1, "{mode}");
        assert!(
            matches!(results[0].result, Err(BatchError::NetworkError(_))),
            "{:?}, {mode}",
            results[0].result
        );
        match &results[1].result {
            Err(BatchError::Other(message)) => unsent_errors.push(message.clone()),
            other => panic!("unsent write: {other:?}, {mode}"),
        }
        assert!(
            matches!(results[2].result, Err(BatchError::NetworkError(_))),
            "{:?}, {mode}",
            results[2].result
        );
    }
    assert_eq!(
        unsent_errors[0], unsent_errors[1],
        "same error at both limits"
    );
}

#[tokio::test]
async fn dependent_bool_write_is_not_sent_when_its_reread_fails() {
    // Whole-DWORD path (the controller refuses Read Modify Write Tag): the
    // first write is rejected, so the second must reread the DWORD when it is
    // sent; that read fails too. The second write is never sent.
    let probe = SimulatedPlc::start_with_behavior(SimBehavior {
        reject_read_modify_write: true,
        ..SimBehavior::default()
    })
    .await;
    learn_read_modify_write_is_refused(&probe).await;
    let earlier_reads = probe.read_count("BOOL_ARRAY");
    let earlier_writes = probe.write_count("BOOL_ARRAY");

    for continue_on_error in [true, false] {
        for max_operations_per_packet in [1, 2] {
            // Reads of BOOL_ARRAY in the batch: the DWORD read that prepares
            // the first write, then the reread of the second. The earlier
            // write already learned the array's kind.
            let sim = SimulatedPlc::start_with_behavior(SimBehavior {
                reject_read_modify_write: true,
                fail_write_once_on_counts: vec![("BOOL_ARRAY".to_string(), earlier_writes + 1)],
                fail_read_once_on_counts: vec![("BOOL_ARRAY".to_string(), earlier_reads + 2)],
                ..SimBehavior::default()
            })
            .await;
            let mut client = learn_read_modify_write_is_refused(&sim).await;
            client.configure_batch_operations(BatchConfig {
                max_operations_per_packet,
                continue_on_error,
                optimize_packet_packing: false,
                ..BatchConfig::default()
            });

            let outcome = client
                .execute_batch(&[
                    BatchOperation::Write {
                        tag_name: "BOOL_ARRAY[1]".to_string(),
                        value: PlcValue::Bool(true),
                    },
                    BatchOperation::Write {
                        tag_name: "BOOL_ARRAY[2]".to_string(),
                        value: PlcValue::Bool(true),
                    },
                ])
                .await;

            let mode = format!("max_ops={max_operations_per_packet} continue={continue_on_error}");
            // A controller that answers the rejection with 0x1E stops a batch
            // without continue_on_error before the reread.
            let reads = sim.read_count("BOOL_ARRAY") - earlier_reads;
            if continue_on_error {
                assert_eq!(reads, 2, "{mode}");
            } else {
                assert!(matches!(reads, 1 | 2), "{reads} reads, {mode}");
            }
            assert_eq!(
                sim.write_count("BOOL_ARRAY") - earlier_writes,
                1,
                "only the first write was sent, {mode}"
            );
            match outcome {
                Ok(results) => {
                    assert!(continue_on_error, "{mode}");
                    assert!(results[0].result.is_err(), "{mode}");
                    assert!(results[1].result.is_err(), "{mode}");
                }
                Err(_) => assert!(!continue_on_error, "{mode}"),
            }
            for name in ["BOOL_ARRAY[1]", "BOOL_ARRAY[2]"] {
                // When the batch stopped before the reread, the injected read
                // failure lands on this first readback: read again.
                let value = match client.read_tag(name).await {
                    Ok(value) => value,
                    Err(_) => client.read_tag(name).await.expect("read back"),
                };
                assert_eq!(value, PlcValue::Bool(false), "{name}, {mode}");
            }
        }
    }
}

#[tokio::test]
async fn read_modify_write_bool_writes_to_one_dword_share_a_packet() {
    // Each Read Modify Write request carries only its own bit, so writes to
    // the same DWORD do not depend on each other: one type-check read, then
    // all of them in one packet.
    let sim = SimulatedPlc::start().await;
    let mut client = EipClient::connect(&format!("{}", sim.address))
        .await
        .expect("connect");
    let operations: Vec<BatchOperation> = [1, 2, 4, 5]
        .iter()
        .map(|index| BatchOperation::Write {
            tag_name: format!("BOOL_ARRAY[{index}]"),
            value: PlcValue::Bool(true),
        })
        .collect();
    // Warm the kind cache so only the batch's own requests are counted.
    client.read_tag("BOOL_ARRAY[1]").await.expect("read");
    let before = sim.send_rr_count();
    for result in client.execute_batch(&operations).await.expect("batch") {
        assert!(result.result.is_ok(), "{result:?}");
    }
    assert_eq!(
        sim.send_rr_count() - before,
        2,
        "one DWORD read and one packet"
    );
    for index in [1, 2, 4, 5] {
        assert_eq!(
            client
                .read_tag(&format!("BOOL_ARRAY[{index}]"))
                .await
                .expect("read back"),
            PlcValue::Bool(true)
        );
    }
}

#[tokio::test]
async fn batch_bool_write_keeps_a_bit_the_program_sets_meanwhile() {
    // BOOL_ARRAY[i] starts true when i % 3 == 0, so element 2 starts false.
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    // Skip the kind probe; fire after the read that checks the DWORD's type.
    sim.set_bit_after_read("BOOL_ARRAY", 1, 2);

    let results = client
        .execute_batch(&[BatchOperation::Write {
            tag_name: "BOOL_ARRAY[4]".to_string(),
            value: PlcValue::Bool(true),
        }])
        .await
        .expect("batch");
    assert!(results[0].result.is_ok(), "{:?}", results[0]);

    client.refresh_schema().await;
    for (index, expected) in [(2, true), (3, true), (4, true), (5, false)] {
        assert_eq!(
            client
                .read_tag(&format!("BOOL_ARRAY[{index}]"))
                .await
                .expect("read back"),
            PlcValue::Bool(expected),
            "BOOL_ARRAY[{index}]"
        );
    }
}

#[tokio::test]
async fn batch_bool_writes_fall_back_when_read_modify_write_is_unsupported() {
    let sim = SimulatedPlc::start_with_behavior(SimBehavior {
        reject_read_modify_write: true,
        ..SimBehavior::default()
    })
    .await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");

    let writes = [(1, true), (2, true), (33, true), (36, false)];
    let operations: Vec<BatchOperation> = writes
        .iter()
        .map(|&(index, value)| BatchOperation::Write {
            tag_name: format!("BOOL_ARRAY[{index}]"),
            value: PlcValue::Bool(value),
        })
        .collect();
    for pass in 0..2 {
        for result in client.execute_batch(&operations).await.expect("batch") {
            assert!(result.result.is_ok(), "pass {pass}: {result:?}");
        }
    }

    client.refresh_schema().await;
    for index in 0..40u32 {
        let expected = writes
            .iter()
            .find(|&&(written, _)| written == index)
            .map_or(index % 3 == 0, |&(_, value)| value);
        assert_eq!(
            client
                .read_tag(&format!("BOOL_ARRAY[{index}]"))
                .await
                .expect("read back"),
            PlcValue::Bool(expected),
            "BOOL_ARRAY[{index}]"
        );
    }
}

#[tokio::test]
async fn whole_dword_batch_bool_writes_build_on_each_other() {
    // Without 0x4E every bit write in a batch sends its whole DWORD, so each
    // must carry the bits the earlier writes of the batch set.
    let sim = SimulatedPlc::start_with_behavior(SimBehavior {
        reject_read_modify_write: true,
        ..SimBehavior::default()
    })
    .await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    // Learn the refusal first, so the batch takes the whole-DWORD path at once.
    client
        .write_tag("BOOL_ARRAY[40]", PlcValue::Bool(true))
        .await
        .expect("single write");

    // BOOL_ARRAY[i] starts true when i % 3 == 0: bits 1, 2 and 4 start false.
    let operations: Vec<BatchOperation> = [1, 2, 4]
        .iter()
        .map(|index| BatchOperation::Write {
            tag_name: format!("BOOL_ARRAY[{index}]"),
            value: PlcValue::Bool(true),
        })
        .collect();
    for result in client.execute_batch(&operations).await.expect("batch") {
        assert!(result.result.is_ok(), "{result:?}");
    }

    for index in 0..32u32 {
        let expected = index % 3 == 0 || [1, 2, 4].contains(&index);
        assert_eq!(
            client
                .read_tag(&format!("BOOL_ARRAY[{index}]"))
                .await
                .expect("read back"),
            PlcValue::Bool(expected),
            "BOOL_ARRAY[{index}]"
        );
    }
}

#[tokio::test]
async fn recovered_batch_operations_do_not_stop_a_batch_without_continue_on_error() {
    // Both recoveries finish inside the packet, so a batch that recovers is
    // not a failed batch, even with continue_on_error off.
    let sim = SimulatedPlc::start_with_behavior(SimBehavior {
        reject_read_modify_write: true,
        ..SimBehavior::default()
    })
    .await;
    let addr = format!("{}", sim.address);
    let mut client = EipClient::connect(&addr).await.expect("connect");
    client.configure_batch_operations(BatchConfig {
        continue_on_error: false,
        ..BatchConfig::default()
    });
    // A wrong declaration makes the read recover; 0x4E is refused, so the
    // BOOL write falls back to a whole-DWORD write.
    client.declare_array_kind("BOOL_ARRAY", ArrayKind::Ordinary);

    let results = client
        .execute_batch(&[
            BatchOperation::Read {
                tag_name: "BOOL_ARRAY[33]".to_string(),
            },
            BatchOperation::Write {
                tag_name: "BOOL_ARRAY[4]".to_string(),
                value: PlcValue::Bool(true),
            },
        ])
        .await
        .expect("batch recovers");
    // BOOL_ARRAY[i] starts true when i % 3 == 0.
    assert!(
        matches!(results[0].result, Ok(Some(PlcValue::Bool(true)))),
        "{:?}",
        results[0]
    );
    assert!(matches!(results[1].result, Ok(None)), "{:?}", results[1]);
    assert_eq!(
        client.read_tag("BOOL_ARRAY[4]").await.expect("read back"),
        PlcValue::Bool(true)
    );
}

#[tokio::test]
async fn unrecovered_failure_still_stops_a_batch_without_continue_on_error() {
    // One packet holds a BOOL write the controller refuses with 0x08 (which
    // the client recovers) and a read of an unknown tag (which it cannot):
    // without continue_on_error the 0x1E packet fails, as upstream, and the
    // next packet is not sent.
    let sim = SimulatedPlc::start_with_behavior(SimBehavior {
        reject_read_modify_write: true,
        ..SimBehavior::default()
    })
    .await;
    let mut client = EipClient::connect(&format!("{}", sim.address))
        .await
        .expect("connect");
    client.configure_batch_operations(BatchConfig {
        max_operations_per_packet: 2,
        continue_on_error: false,
        optimize_packet_packing: false,
        ..BatchConfig::default()
    });

    let error = client
        .execute_batch(&[
            BatchOperation::Write {
                tag_name: "BOOL_ARRAY[4]".to_string(),
                value: PlcValue::Bool(true),
            },
            BatchOperation::Read {
                tag_name: "NO_SUCH_TAG".to_string(),
            },
            BatchOperation::Write {
                tag_name: "DINT_TAG".to_string(),
                value: PlcValue::Dint(4242),
            },
        ])
        .await
        .expect_err("the unrecovered failure stops the batch");

    assert!(error.to_string().contains("0x1E"), "{error}");
    assert_eq!(
        sim.write_count("DINT_TAG"),
        0,
        "the next packet was not sent"
    );
}

#[tokio::test]
async fn simulated_plc_get_tag_attributes_known_tag() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");
    let attrs = client
        .get_tag_attributes("DINT_ARRAY")
        .await
        .expect("attributes");

    assert_eq!(attrs.name, "DINT_ARRAY");
    assert_eq!(attrs.data_type, 0x00C4);
    assert_eq!(attrs.data_type_name, "DINT");
    assert_eq!(attrs.template_instance_id, Some(16));
}

// A positive-path fallback test (proving get_tag_attributes/get_udt_definition
// actually recover a real tag's attributes via discovery, not just fail
// gracefully) is intentionally not included here: the simulator has no
// CIP service 0x55 (Get Instance Attribute List) handler, so
// discover_tags_detailed()/discover_program_tags() cannot succeed against
// SimulatedPlc at all yet - a pre-existing gap, not something introduced by
// this fallback. The positive path is proven against real hardware instead
// (see docs/agents/tasks/CODEX-BJ-get-tag-attributes-path-segment-error.md
// and the dated validation record). This test only proves the fallback is
// actually attempted and that a genuinely-missing tag still fails cleanly
// afterward, which the simulator's existing (non-0x55) plumbing supports.
#[tokio::test]
async fn simulated_plc_get_tag_attributes_unknown_tag_still_fails_after_discovery_fallback() {
    let sim = SimulatedPlc::start_with_behavior(SimBehavior {
        reject_get_attribute_list: true,
        ..SimBehavior::default()
    })
    .await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");
    let err = client.get_tag_attributes("MISSING_TAG").await.unwrap_err();

    match err {
        EtherNetIpError::Protocol(message) => assert!(
            message.contains("discovery fallback also failed"),
            "unexpected error message: {message}"
        ),
        other => panic!("expected Protocol error for unknown tag attributes, got: {other:?}"),
    }
}

#[tokio::test]
async fn simulated_plc_get_tag_attributes_unknown_tag_returns_error() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");
    let err = client.get_tag_attributes("MISSING_TAG").await.unwrap_err();

    match err {
        EtherNetIpError::Protocol(message) => assert!(
            message.contains("Get Attribute List") && message.contains("Path segment"),
            "unexpected error message: {message}"
        ),
        other => panic!("expected Protocol error for unknown tag attributes, got: {other:?}"),
    }
}

#[tokio::test]
async fn read_bit_invalid_index_returns_error() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");
    let err = client.read_bit("DINT_TAG", 32).await.unwrap_err();
    match &err {
        EtherNetIpError::Protocol(msg) => assert!(
            msg.contains("0..32"),
            "expected bit index message, got: {}",
            msg
        ),
        other => panic!("expected Protocol error for bit_index 32, got: {:?}", other),
    }
}

#[tokio::test]
async fn simulated_plc_read_bit_write_bit() {
    let sim = SimulatedPlc::start().await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");
    // DINT_TAG is 1234; bit 0 is 0, bit 1 is 1, bit 2 is 0, etc.
    let bit0 = client.read_bit("DINT_TAG", 0).await.expect("read bit 0");
    assert!(!bit0);
    let bit1 = client.read_bit("DINT_TAG", 1).await.expect("read bit 1");
    assert!(bit1);

    client
        .write_bit("DINT_TAG", 0, true)
        .await
        .expect("write bit 0");
    let bit0_after = client
        .read_bit("DINT_TAG", 0)
        .await
        .expect("read bit 0 after write");
    assert!(bit0_after);
}

#[tokio::test]
async fn simulated_plc_timeout_failure_mode() {
    let sim = SimulatedPlc::start_with_behavior(SimBehavior {
        drop_send_rr_response_after: Some(2),
        ..Default::default()
    })
    .await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");
    let err = client.read_tag("DINT_TAG").await.unwrap_err();

    match err {
        EtherNetIpError::Timeout(duration) => {
            assert_eq!(duration, std::time::Duration::from_secs(10));
        }
        other => panic!("expected timeout error, got: {:?}", other),
    }

    let next_err = client.read_tag("REAL_TAG").await.unwrap_err();
    assert!(
        matches!(next_err, EtherNetIpError::ConnectionLost(_)),
        "expected poisoned connection to fail fast, got: {next_err:?}"
    );
}

#[tokio::test]
async fn simulated_plc_sender_context_mismatch_poisons_connection() {
    let sim = SimulatedPlc::start_with_behavior(SimBehavior {
        corrupt_sender_context_after: Some(2),
        ..Default::default()
    })
    .await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");
    let err = client.read_tag("DINT_TAG").await.unwrap_err();

    match err {
        EtherNetIpError::Protocol(message) => assert!(
            message.contains("sender_context mismatch"),
            "unexpected protocol error: {message}"
        ),
        other => panic!("expected sender_context Protocol error, got: {other:?}"),
    }

    let next_err = client.read_tag("REAL_TAG").await.unwrap_err();
    assert!(
        matches!(next_err, EtherNetIpError::ConnectionLost(_)),
        "expected mismatched context to poison connection, got: {next_err:?}"
    );
}

#[tokio::test]
async fn simulated_plc_manual_reconnect_after_disconnect() {
    let sim = SimulatedPlc::start_with_behavior(SimBehavior {
        disconnect_on_send_rr_after: Some(3),
        ..Default::default()
    })
    .await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");

    let first = client.read_tag("DINT_TAG").await.expect("first read");
    assert_eq!(first, PlcValue::Dint(1234));

    let err = client.read_tag("DINT_TAG").await.unwrap_err();
    assert!(
        matches!(err, EtherNetIpError::Io(_) | EtherNetIpError::Timeout(_)),
        "expected transport-level failure after forced disconnect, got: {err:?}"
    );

    // Industrial clients commonly recover by reconnecting after transport loss.
    let mut reconnected = EipClient::connect(&addr).await.expect("reconnect");
    let value = reconnected
        .read_tag("DINT_TAG")
        .await
        .expect("read after reconnect");
    assert_eq!(value, PlcValue::Dint(1234));
}

#[tokio::test]
async fn simulated_plc_partial_batch_failures_are_isolated() {
    let sim = SimulatedPlc::start_with_behavior(SimBehavior {
        fail_read_tags: vec!["FAIL_TAG".to_string()],
        ..Default::default()
    })
    .await;
    let addr = format!("{}", sim.address);

    let mut client = EipClient::connect(&addr).await.expect("connect");
    let results = client
        .read_tags_batch(&["DINT_TAG", "FAIL_TAG"])
        .await
        .expect("batch read should complete with per-op results");

    assert_eq!(results.len(), 2);
    assert_eq!(results[0].0, "DINT_TAG");
    assert_eq!(results[1].0, "FAIL_TAG");

    match &results[0].1 {
        Ok(PlcValue::Dint(value)) => assert_eq!(*value, 1234),
        other => panic!("expected successful DINT read, got: {:?}", other),
    }

    match &results[1].1 {
        Err(BatchError::CipError { status, .. }) => {
            assert_eq!(*status, 0x04);
        }
        other => panic!("expected CIP error for failed tag, got: {:?}", other),
    }
}
