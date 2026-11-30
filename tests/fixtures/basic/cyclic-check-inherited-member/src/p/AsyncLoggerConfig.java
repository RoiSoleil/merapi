package p;

public class AsyncLoggerConfig extends LoggerConfig {
    public static <B extends Builder<B>> B newAsyncBuilder() {
        return new Builder<B>().asBuilder();
    }

    public static class Builder<B extends Builder<B>> extends LoggerConfig.Builder<B> {
        @Override
        public LoggerConfig build() {
            return new AsyncLoggerConfig();
        }
    }

    public static class RootLogger extends LoggerConfig {
        public static <B extends Builder<B>> B newAsyncRootBuilder() {
            return new Builder<B>().asBuilder();
        }

        public static class Builder<B extends Builder<B>> extends RootLogger.Builder<B> {
            @Override
            public LoggerConfig build() {
                return new RootLogger();
            }
        }
    }

    public static void main(String[] args) {
        System.out.println(RootLogger.newAsyncRootBuilder().build().getClass().getName());
    }
}
