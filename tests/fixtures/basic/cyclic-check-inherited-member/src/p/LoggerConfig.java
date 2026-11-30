package p;

public class LoggerConfig {
    public static class Builder<B extends Builder<B>> {
        public B asBuilder() {
            return (B) this;
        }

        public LoggerConfig build() {
            return new LoggerConfig();
        }
    }

    public static class RootLogger extends LoggerConfig {
        public static <B extends Builder<B>> B newRootBuilder() {
            return new Builder<B>().asBuilder();
        }

        public static class Builder<B extends Builder<B>> {
            public B asBuilder() {
                return (B) this;
            }

            public LoggerConfig build() {
                return new RootLogger();
            }
        }
    }
}
