package p;

interface Common {
    interface Credentials {
        interface Secret {
            Provider provider();
        }

        Secret clientSecret();

        interface Provider {
            String name();
        }
    }

    Credentials credentials();
}
