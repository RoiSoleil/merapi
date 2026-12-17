package p;

interface CryptoManagerPasswordHandler {
    class passwordDetails {
        public String getPassword() {
            return "none";
        }

        public int getPersistForSeconds() {
            return 0;
        }
    }

    passwordDetails getPassword();
}

class BiglyCase {
    static class passwordDetails {
        passwordDetails(char[] password, int persist) {
        }
    }

    static String name() {
        CryptoManagerPasswordHandler handler = new CryptoManagerPasswordHandler() {
            @Override
            public passwordDetails getPassword() {
                return new passwordDetails() {
                    @Override
                    public String getPassword() {
                        return "trout";
                    }

                    @Override
                    public int getPersistForSeconds() {
                        return 10;
                    }
                };
            }
        };
        CryptoManagerPasswordHandler.passwordDetails details = handler.getPassword();
        return details.getPassword() + " " + details.getPersistForSeconds();
    }
}
