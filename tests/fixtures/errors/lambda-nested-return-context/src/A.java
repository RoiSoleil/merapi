import java.util.concurrent.CompletionStage;
import java.util.function.Function;
import java.util.function.Supplier;

class LambdaNestedReturnContext {
    private CompletionStage<String> test() {
        return null;
    }

    private CompletionStage<Integer> test2() {
        return null;
    }

    public static <T> Function<Throwable, T> test3() {
        return null;
    }

    private Supplier<CompletionStage<Integer>> createSupplier() {
        return () -> test().thenCompose(value -> {
            return () -> test2().exceptionally(test3());
        });
    }
}
