package ext;

import base.LoggerConfig;

public class AsyncLoggerConfig extends LoggerConfig {
    public static <B extends Builder<B>> B newAsyncBuilder() {
        return new Builder<B>().asBuilder();
    }

    public static class Builder<B extends Builder<B>> extends LoggerConfig.Builder<B> {
        @Override
        public String build() {
            return "async " + super.build();
        }
    }

    public static class RootLogger extends LoggerConfig {
        public static <B extends Builder<B>> B newAsyncRootBuilder() {
            return new Builder<B>().asBuilder();
        }

        public static class Builder<B extends Builder<B>> extends RootLogger.Builder<B> {
            @Override
            public String build() {
                return "async " + super.build();
            }
        }
    }

    public static void main(String[] args) {
        System.out.println(AsyncLoggerConfig.newAsyncBuilder().build());
        System.out.println(RootLogger.newAsyncRootBuilder().build());
    }
}
