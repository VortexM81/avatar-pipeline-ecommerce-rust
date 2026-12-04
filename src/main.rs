mod avatar_pipeline;

use avatar_pipeline::{avatar_plan, InfraiClient};
use std::env;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file = env::args().nth(1).ok_or("usage: avatar-pipeline <image-file> <user-id> [filename]")?;
    let user_id = env::args().nth(2).ok_or("usage: avatar-pipeline <image-file> <user-id> [filename]")?;
    let filename = env::args().nth(3).unwrap_or_else(|| "avatar-upload".into());
    let client = InfraiClient::from_env()?;
    let uploaded = client.upload(&file, &filename)?;
    let cropped = client.smart_crop(&uploaded.id)?;
    let plan = avatar_plan(uploaded.width, uploaded.height);
    let processed = client.resize(&cropped, &plan)?;
    client.write_user_avatar(&user_id, &processed.id)?;
    println!("avatar processed: user={user_id} image={} size={}x{}", processed.id, processed.width, processed.height);
    Ok(())
}
