package p;

interface Tenant extends Common {
    Provider provider();

    enum Provider {
        APPLE,
        GOOGLE
    }
}
