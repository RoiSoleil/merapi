class GenericInferenceCheck {
    interface SAM {
        void m();
    }

    <Z> void call(Z z) {
    }

    void test() {
        call(() -> { });
    }
}
