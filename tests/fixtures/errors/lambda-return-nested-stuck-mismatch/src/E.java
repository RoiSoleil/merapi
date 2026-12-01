import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionStage;
import java.util.function.Function;

class E {
    static <U> CompletableFuture<U> cf(U u) {
        return CompletableFuture.completedFuture(u);
    }

    static <T, U> CompletableFuture<U> compose(T t, Function<? super T, ? extends CompletionStage<U>> f) {
        return f.apply(t).toCompletableFuture();
    }

    Object run(int r) {
        return compose(r, x -> {
            if (x == 0) {
                return cf(() -> {});
            }
            return cf("");
        });
    }
}
