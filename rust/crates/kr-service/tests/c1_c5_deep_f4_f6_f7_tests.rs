use kr_service::custom_map_store::{CustomMapPolicy, ValidatedCustomMap};
use kr_service::f7_custom_map_sync::{
    CustomMapActor, CustomMapObjectDispatcher, CustomMapObjectPolicy,
};
use kr_wire::kr00967::custom_map::{CustomMapBlob, CustomMapPublish, CustomMapRequest};
use std::collections::BTreeMap;

struct NoNative;
impl CustomMapObjectPolicy for NoNative {
    fn validate_publish(
        &self,
        _actor: CustomMapActor,
        _editor: bool,
        _publish: &CustomMapPublish,
    ) -> Result<ValidatedCustomMap, kr_service::f7_custom_map_sync::CustomMapSyncError> {
        Err(kr_service::f7_custom_map_sync::CustomMapSyncError::UnresolvedContract)
    }
}
#[test]
fn custom_map_policy_is_fail_closed_until_native_validator_is_supplied() {
    let root = std::env::temp_dir().join(format!("p472-{}", std::process::id()));
    let mut store = kr_service::custom_map_store::CustomMapStore::with_palette(
        &root,
        CustomMapPolicy {
            enabled: true,
            max_maps_per_owner: 2,
            max_payload_bytes: 8192,
        },
        BTreeMap::from([(0, true)]),
    )
    .unwrap();
    let mut dispatcher = CustomMapObjectDispatcher {
        store: &mut store,
        policy: &NoNative,
    };
    let request = CustomMapRequest::PublishSlot {
        publish: CustomMapPublish {
            arg: 1,
            name: vec![b'n'],
            slot: 0,
            key: 1,
            map: CustomMapBlob(vec![1]),
        },
    };
    let result = dispatcher.dispatch(
        CustomMapActor {
            account_id: 1,
            now_utc: 1,
        },
        200,
        2,
        &request.encode().unwrap(),
    );
    assert!(matches!(
        result,
        Err(kr_service::f7_custom_map_sync::CustomMapSyncError::UnresolvedContract)
    ));
    let _ = std::fs::remove_dir_all(root);
}
