//! What becomes of presents when something goes wrong with generated pictures. On Windows' own card in software: the real one has nothing to do here.
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;

use super::*;

fn soft() -> Option<ID3D12Device> {
    // SAFETY: plain creations.
    unsafe {
        let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).ok()?;
        let card: IDXGIAdapter1 = factory.EnumWarpAdapter().ok()?;
        let mut device = None;
        D3D12CreateDevice(&card, D3D_FEATURE_LEVEL_11_0, &mut device).ok()?;
        device
    }
}

fn queue(device: &ID3D12Device, kind: D3D12_COMMAND_LIST_TYPE) -> ID3D12CommandQueue {
    // SAFETY: a plain creation.
    unsafe { device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: kind, ..Default::default() }) }.unwrap()
}

#[test]
fn eight_in_a_row_are_enough_and_that_is_said_once() {
    let mut row = Row::default();
    assert!((0..50).all(|i| !row.went(i % ENOUGH == 0)), "never so many in a row");
    row.went(true);
    assert!((1..ENOUGH).all(|_| !row.went(false)) && row.went(false));
    assert!((0..50).all(|_| !row.went(false)));
}

#[test]
fn a_list_somebody_gave_up_in_the_middle_does_not_end_all_presents() {
    let Some(device) = soft() else { return };
    let engine = queue(&device, D3D12_COMMAND_LIST_TYPE_DIRECT);
    let mut air = Air::new(&device).unwrap();
    for _ in 0..3 * IN_THE_AIR {
        air.open(&device).expect("the list that was left open is to be had again");
    }
    let n = air.open(&device).unwrap();
    air.fly(n, &engine, By::Engine).unwrap();
    air.wait(air.last[By::Engine as usize], By::Engine).unwrap();
    assert_eq!(air.all.len(), 1);
}

#[test]
fn nobody_waits_for_a_list_that_never_went() {
    let Some(device) = soft() else { return };
    let beside = queue(&device, D3D12_COMMAND_LIST_TYPE_COMPUTE);
    let mut air = Air::new(&device).unwrap();
    // (More than there are places: the next in turn was waited for, which had no signal behind it.)
    for _ in 0..2 * IN_THE_AIR + 1 {
        let n = air.opened(&device, true).unwrap();
        // SAFETY: a list of the test's own, open. (Closed twice it is refused, as one with a fault in it is.)
        unsafe { air.beside[n].list.Close() }.unwrap();
        assert!(air.fly(n, &beside, By::Beside).is_err());
    }
    let n = air.opened(&device, true).unwrap();
    air.fly(n, &beside, By::Beside).unwrap();
    air.wait(air.last[By::Beside as usize], By::Beside).unwrap();
}

#[test]
fn what_was_made_beside_goes_when_the_card_is_through_with_it() {
    let Some(device) = soft() else { return };
    let beside = queue(&device, D3D12_COMMAND_LIST_TYPE_COMPUTE);
    let mut air = Air::new(&device).unwrap();
    let maker = Arc::new(());
    let n = air.opened(&device, true).unwrap();
    air.beside[n].keeps.push(Box::new(maker.clone()));
    air.lets_go();
    assert_eq!(Arc::strong_count(&maker), 2, "its list is not on the way yet");
    air.fly(n, &beside, By::Beside).unwrap();
    air.wait(air.last[By::Beside as usize], By::Beside).unwrap();
    air.lets_go();
    assert_eq!(Arc::strong_count(&maker), 1);
}
