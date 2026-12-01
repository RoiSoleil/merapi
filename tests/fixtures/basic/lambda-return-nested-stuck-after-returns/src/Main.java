import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionStage;
import java.util.function.Function;

public class Main {
    static final Runnable NOOP = () -> System.out.println("noop");

    static <T, U> CompletableFuture<U> compose(T t, Function<? super T, ? extends CompletionStage<U>> f) {
        return f.apply(t).toCompletableFuture();
    }

    static void run(int r) {
        compose(r, x -> {
            switch (x) {
                case 0 -> {
                    return CompletableFuture.completedFuture(() -> System.out.println("zero"));
                }
                case 1 -> {
                    return CompletableFuture.completedFuture(x).thenApply(y -> {
                        if (y > 5) {
                            return NOOP;
                        }
                        return () -> System.out.println("one");
                    });
                }
                default -> {
                    return CompletableFuture.completedFuture(x).thenApply(y -> {
                        if (y > 5) {
                            return NOOP;
                        }
                        return (Runnable) () -> System.out.println("other");
                    });
                }
            }
        }).thenAccept(Runnable::run);
    }

    public static void main(String[] args) {
        run(0);
        run(1);
        run(2);
        run(9);
    }
}
