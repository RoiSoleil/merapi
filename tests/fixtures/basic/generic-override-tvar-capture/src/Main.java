import java.util.Map;
import java.util.function.Function;

interface Traversable<T> {
    default <U> Traversable<U> map(Function<? super T, ? extends U> f) {
        return null;
    }
}

interface Iterator<T> extends Traversable<T> {
    @Override
    default <U> Iterator<U> map(Function<? super T, ? extends U> f) {
        return new Iterator<U>() {};
    }
}

interface ValueValidator<T, X> {
    default <X2> ValueValidator<T, X2> map(Function<? super X, ? extends X2> mapper) {
        return null;
    }

    default <X2> ValueValidator<T, X2> andThen(ValueValidator<? super X, X2> validator) {
        return null;
    }

    default <A> ValueValidator<A, X> compose(Function<? super A, ? extends T> mapper) {
        return null;
    }
}

interface Arguments1Validator<A1, X> extends ValueValidator<A1, X> {
    @Override
    default <X2> Arguments1Validator<A1, X2> map(Function<? super X, ? extends X2> mapper) {
        return new Arguments1Validator<A1, X2>() {};
    }

    @Override
    default <X2> Arguments1Validator<A1, X2> andThen(ValueValidator<? super X, X2> validator) {
        return new Arguments1Validator<A1, X2>() {};
    }

    @Override
    default <A> Arguments1Validator<A, X> compose(Function<? super A, ? extends A1> mapper) {
        return new Arguments1Validator<A, X>() {};
    }
}

interface ServiceDescriptor<T> {
    default <U extends T> ServiceDescriptor<U> asType(Class<U> type) {
        return null;
    }
}

interface WebDeploymentServiceDescriptor<T> extends ServiceDescriptor<T> {
    @Override
    default <U extends T> WebDeploymentServiceDescriptor<U> asType(Class<U> type) {
        return new WebDeploymentServiceDescriptor<U>() {};
    }
}

interface Iso<A, B> {
    interface Simple<A, B> extends Iso<A, B> {
        default <C> Simple<A, C> andThen(Simple<B, C> f) {
            return null;
        }
    }
}

interface TypeSafeKey<A, B> extends Iso.Simple<A, B> {
    @Override
    default <C> TypeSafeKey<A, C> andThen(Iso.Simple<B, C> f) {
        return new TypeSafeKey<A, C>() {};
    }
}

interface Fn1<A, B> {
    B apply(A a);
}

interface Identity<F> {}

interface Optic<P, F, S, T, A, B> {
    default <R> Optic<P, F, R, T, A, B> mapS(Fn1<? super R, ? extends S> fn) {
        return null;
    }
}

interface ProtoOptic<P, S, T, A, B> extends Optic<P, Identity<?>, S, T, A, B> {
    @Override
    default <R> ProtoOptic<P, R, T, A, B> mapS(Fn1<? super R, ? extends S> fn) {
        return new ProtoOptic<P, R, T, A, B>() {};
    }
}

public class Main {
    static <T, X> Arguments1Validator<T, X> validate(Arguments1Validator<T, X> v, Function<? super X, ? extends X> f) {
        return v.map(f);
    }

    static <T, U> Iterator<U> map(Iterator<T> it, Function<? super T, ? extends U> f) {
        return it.map(f);
    }

    static ProtoOptic<String, String, String, String, String> proto(
            ProtoOptic<String, String, String, String, String> p) {
        return p.mapS(x -> x);
    }

    public static void main(String[] args) {
        System.out.println("ok");
    }
}
