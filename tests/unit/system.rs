#[test]
fn system_sync_ids_are_safe_for_api_paths() {
    assert!(super::valid_system_id("system-1_2"));
    assert!(!super::valid_system_id(""));
    assert!(!super::valid_system_id("../other"));
}

#[test]
#[ignore = "reads this machine"]
fn detects_this_machine() {
    let (model, vendor) = super::gpu();
    println!(
        "{} | {} | gpu={model} ({vendor}) | drv={} | cpu={} | arch={}",
        super::os_release(),
        std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .unwrap()
            .trim(),
        super::driver(),
        super::field(
            &std::fs::read_to_string("/proc/cpuinfo").unwrap(),
            "model name"
        ),
        std::env::consts::ARCH
    );
}
