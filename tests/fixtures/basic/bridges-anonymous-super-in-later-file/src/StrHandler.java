abstract class StrHandler extends Handler<String> {}

abstract class Handler<T> {
    public abstract void handle(T t);
}
