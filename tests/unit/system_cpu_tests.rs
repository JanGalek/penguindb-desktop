use super::clean_cpu;

#[test]
fn cleans_cpu_names() {
    assert_eq!(
        clean_cpu("AMD FX(tm)-8350 Eight-Core Processor"),
        "AMD FX-8350"
    );
    assert_eq!(
        clean_cpu("Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz"),
        "Intel Core i7-9700K"
    );
    assert_eq!(
        clean_cpu("AMD Ryzen 7 5800X 8-Core Processor"),
        "AMD Ryzen 7 5800X"
    );
    assert_eq!(
        clean_cpu("AMD Ryzen 7 7840U w/ Radeon 780M Graphics"),
        "AMD Ryzen 7 7840U"
    );
    assert_eq!(super::clean_kernel("7.3.3-200.fc44.x86_64"), "7.3.3");
    assert_eq!(super::clean_kernel("6.17.2-2-cachyos"), "6.17.2");
    assert_eq!(
        super::clean_distro("Fedora Linux 44 (KDE Plasma Desktop Edition)"),
        "Fedora Linux 44"
    );
    assert_eq!(
        super::clean_distro("Linux Mint 22 Cinnamon"),
        "Linux Mint 22"
    );
    assert_eq!(super::clean_distro("Arch Linux"), "Arch Linux");
    assert_eq!(
        super::clean_distro("Ubuntu 24.04.1 LTS"),
        "Ubuntu 24.04.1 LTS"
    );
    assert_eq!(super::clean_gpu("AMD Radeon RX 7600"), "Radeon RX 7600");
    assert_eq!(
        super::clean_gpu("NVIDIA GeForce RTX 3070"),
        "GeForce RTX 3070"
    );
    assert_eq!(
        clean_cpu("13th Gen Intel(R) Core(TM) i7-13700K"),
        "13th Gen Intel Core i7-13700K"
    );
}
