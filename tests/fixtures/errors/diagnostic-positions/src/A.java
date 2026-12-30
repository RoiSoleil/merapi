import java.util.*;
class T8153884 {
    void test() {
        Runnable r = () -> (foo());
    }
    void foo() {}
}
class TargetType68 {
    static class XYChart<X, Y> {
        static final class Series<X, Y> { Series(String name, ObservableList<XYChart.Data<X, Y>> data) {} }
        static final class Data<X, Y> {}
        ObservableList<XYChart.Series<X, Y>> getData() { return null; }
    }
    interface ObservableList<X> extends List<X> { boolean setAll(Collection<? extends X> col); }
    static class FXCollections { static <E> ObservableList<E> observableList(List<E> l) { return null; } }
    private void testMethod() {
        XYChart<Number, Number> numberChart = null;
        List<XYChart.Data<Number, Number>> data1 = new ArrayList<>();
        List<XYChart.Data<Number, Number>> data2 = new ArrayList<>();
        numberChart.getData().setAll(Arrays.asList(
            new XYChart.Series<>("Data", FXCollections.observableList(data1)),
            new XYChart.Series<>("Data", FXCollections.observableList(data2)) {}));
    }
}
