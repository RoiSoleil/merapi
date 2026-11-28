import java.util.function.BiFunction;

public class VarLambda {
    BiFunction<Integer, Integer, Integer> f = (var a, var b) -> a + b;
    BiFunction<Integer, Integer, Integer> g = (var a, var b) -> a - b;
}
