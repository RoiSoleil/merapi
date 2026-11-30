package base;

public class LoggerConfig {
    public static class Builder<B extends Builder<B>> {
        @SuppressWarnings("unchecked")
        public B asBuilder() {
            return (B) this;
        }

        public String build() {
            return "logger";
        }
    }

    public static class RootLogger extends LoggerConfig {
        public static class Builder<B extends Builder<B>> extends LoggerConfig.Builder<B> {
            @Override
            public String build() {
                return "root";
            }
        }
    }
}
