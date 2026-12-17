package p;

final class ImplCase implements Tenant {
    @Override
    public Credentials credentials() {
        return new Credentials() {
            @Override
            public Secret clientSecret() {
                return new Secret() {
                    @Override
                    public Provider provider() {
                        return new Provider() {
                            @Override
                            public String name() {
                                return "secret";
                            }
                        };
                    }
                };
            }
        };
    }

    @Override
    public Provider provider() {
        return Provider.APPLE;
    }

    static String describe() {
        ImplCase impl = new ImplCase();
        return impl.credentials().clientSecret().provider().name() + " " + impl.provider();
    }
}
