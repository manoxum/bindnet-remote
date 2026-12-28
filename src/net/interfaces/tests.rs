use std::net::Ipv4Addr;

use if_addrs::Ifv4Addr;

use super::*;

fn card(name: &str, ip: [u8; 4]) -> Interface {
    let addr = IfAddr::V4(Ifv4Addr { ip: ip.into(), netmask: Ipv4Addr::new(255, 255, 255, 0), prefixlen: 24, broadcast: None });
    Interface { name: name.into(), addr, index: None }
}

/// Um celular no hotspot liga-se aos dois endereços do computador: é o mesmo rádio nos dois casos.
#[test]
fn both_addresses_reached_over_the_hotspot_are_one_medium() {
    let all = [card("cabo-x", [10, 1, 0, 5]), card("radio-x", [10, 2, 0, 1])];
    let name = |local: [u8; 4], remote: [u8; 4]| medium_between(&all, &IpAddr::from(local), &IpAddr::from(remote)).name;
    assert_eq!(name([10, 2, 0, 1], [10, 2, 0, 9]), "Cabo (radio-x)");
    assert_eq!(name([10, 1, 0, 5], [10, 2, 0, 9]), "Cabo (radio-x)", "passa pelo rádio, não pelo cabo");
    assert_eq!(name([10, 1, 0, 5], [10, 1, 0, 9]), "Cabo (cabo-x)");
    // Para lá de um router vale a placa do endereço, como antes.
    assert_eq!(name([10, 1, 0, 5], [10, 9, 0, 9]), "Cabo (cabo-x)");
    assert_eq!(name([10, 7, 0, 5], [10, 2, 0, 9]), "Rede", "endereço que não é daqui");
}
