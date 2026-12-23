use std::path::Path;
use anyhow::Result;

#[derive(Clone,Copy)]
pub enum Mode { Prepared, Managed, Automatic, Install, Update }

pub fn prepare(dir:&Path, mode: Mode, download: impl FnOnce()->Result<()>, latest:impl FnOnce()->Result<String>)->Result<String>{
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use anyhow::bail;

    #[test]
    fn offline_and_current_builds_skip_download(){
        let tmp=tempfile::tempdir().unwrap();
        let dir=tmp.path();
        fs::write(dir.join("AstroServer.exe"),"game").unwrap();
        fs::write(dir.join("build.version"),"1.10.0-DS-SHP").unwrap();
        for mode in [Mode::Prepared,Mode::Managed] {
            assert_eq!(prepare(dir,mode,||panic!("download"),||panic!("lookup")).unwrap(),"1.10.0");
        }
        for version in ["1.9.0","1.10","1.10.0.0"] {
            assert_eq!(prepare(dir,Mode::Automatic,||panic!("download"),|| Ok(version.into())).unwrap(),"1.10.0");
        }
        let updated=prepare(dir,Mode::Automatic,||{
            fs::write(dir.join("build.version"),"1.11.0")?;
            Ok(())
        },||Ok("1.11.0".into())).unwrap();
        assert_eq!(updated,"1.11.0");
    }

    #[test]
    fn fallback_requires_automatic_mode_and_a_still_valid_build(){
        let tmp=tempfile::tempdir().unwrap();
        let dir=tmp.path();
        fs::write(dir.join("AstroServer.exe"),"game").unwrap();
        fs::write(dir.join("build.version"),"1.10.0").unwrap();
        let offline=||bail!("unavailable");
        assert!(prepare(dir,Mode::Update,||bail!("failed"),offline).is_err());
        assert_eq!(prepare(dir,Mode::Automatic,||bail!("failed"),offline).unwrap(),"1.10.0");
        assert!(prepare(dir,Mode::Automatic,||{
            fs::write(dir.join("AstroServer.exe"),"")?;
            bail!("incomplete")
        },offline).is_err());
    }
}
