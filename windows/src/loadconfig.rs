#[repr(C)]
pub struct LoadConfig {
    size: u32,
    time_date_stamp: u32,
    major_version: u16,
    minor_version: u16,
    global_flags_clear: u32,
    global_flags_set: u32,
    critical_section_default_timeout: u32,
    de_commit_free_block_threshold: u64,
    de_commit_total_free_threshold: u64,
    lock_prefix_table: u64,
    maximum_allocation_size: u64,
    virtual_memory_threshold: u64,
    process_affinity_mask: u64,
    process_heap_flags: u32,
    csd_version: u16,
    dependent_load_flags: u16,
    edit_list: u64,
    security_cookie: u64,
    se_handler_table: u64,
    se_handler_count: u64,
}

const SYSTEM32_ONLY: u16 = 0x800;

#[used]
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static _load_config_used: LoadConfig = LoadConfig {
    size: size_of::<LoadConfig>() as u32,
    time_date_stamp: 0,
    major_version: 0,
    minor_version: 0,
    global_flags_clear: 0,
    global_flags_set: 0,
    critical_section_default_timeout: 0,
    de_commit_free_block_threshold: 0,
    de_commit_total_free_threshold: 0,
    lock_prefix_table: 0,
    maximum_allocation_size: 0,
    virtual_memory_threshold: 0,
    process_affinity_mask: 0,
    process_heap_flags: 0,
    csd_version: 0,
    dependent_load_flags: SYSTEM32_ONLY,
    edit_list: 0,
    security_cookie: 0,
    se_handler_table: 0,
    se_handler_count: 0,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fields_sit_where_windows_reads_them() {
        assert_eq!(size_of::<LoadConfig>(), 112);
        assert_eq!(std::mem::offset_of!(LoadConfig, dependent_load_flags), 78);
        assert_eq!(std::mem::offset_of!(LoadConfig, se_handler_count), 104);
    }
}
