enum Main {
    A {
        protected void finalize() {
        }
    },
    B;

    private void finalize() {
    }
}
