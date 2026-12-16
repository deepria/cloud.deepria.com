fn main() {
    println!("cargo:rerun-if-env-changed=APP_REVISION");
    println!("cargo:rerun-if-changed=../../db/migrations");
}
