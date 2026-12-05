using System.ComponentModel;
using Makhon.Settings.Services;
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.Foundation;

namespace Makhon.Settings.Pages;

public sealed partial class ScrollingPage : Page
{
    public MainViewModel VM => App.VM;

    // "Try it": pixels per wheel unit (3 lines of 20 px per notch, like a typical document).
    private const double PxPerUnit = 60.0 / 120.0;
    private readonly TranslateTransform _tryShift = new();
    private double _tryOffset;
    private readonly List<(double T, int Delta)> _wheel = new();
    private readonly System.Diagnostics.Stopwatch _clock = System.Diagnostics.Stopwatch.StartNew();
    private bool _rendering;

    public ScrollingPage()
    {
        InitializeComponent();
        BuildTryContent();
        VM.PropertyChanged += OnVmChanged;
        ActualThemeChanged += (_, _) =>
        {
            DrawCurve();
            foreach (var row in TryContent.Children.OfType<Grid>())
                if (row.Background is not null) row.Background = RowInk.Fill;
        };
        Unloaded += (_, _) =>
        {
            VM.PropertyChanged -= OnVmChanged;
            StopRendering();
        };
    }

    private void OnVmChanged(object? sender, PropertyChangedEventArgs e) => DrawCurve();

    private void Reset_Click(object sender, RoutedEventArgs e) => VM.ResetToDefaults();

    // ---- curve preview ----------------------------------------------------------------------

    private void CurveCanvas_SizeChanged(object sender, SizeChangedEventArgs e) => DrawCurve();

    private void DrawCurve()
    {
        var w = CurveCanvas.ActualWidth;
        var h = CurveCanvas.ActualHeight;
        if (w < 10 || h < 10) return;
        CurveCanvas.Children.Clear();

        var p = VM.PreviewParams();
        const double duration = 1.0;
        var one = Preview.Run(p, [0.0], duration);
        var spin = Preview.Run(p, [0.0, 0.03, 0.06, 0.09, 0.12], duration);
        var max = Math.Max(spin[^1].Pos, one[^1].Pos) * 1.08;
        if (max <= 0) return;

        var grid = GridInk.Fill;
        for (var i = 1; i <= 4; i++)
        {
            var x = w * i / 5;
            CurveCanvas.Children.Add(new Line { X1 = x, X2 = x, Y1 = 0, Y2 = h, Stroke = grid, StrokeThickness = 1 });
        }
        CurveCanvas.Children.Add(new Line { X1 = 0, X2 = w, Y1 = h - 0.5, Y2 = h - 0.5, Stroke = grid, StrokeThickness = 1 });

        var glideX = Math.Min(1, VM.GlideMs / 1000 / duration) * w;
        CurveCanvas.Children.Add(new Line
        {
            X1 = glideX, X2 = glideX, Y1 = 0, Y2 = h,
            Stroke = FaintInk.Fill,
            StrokeThickness = 1, StrokeDashArray = [3, 3],
        });

        CurveCanvas.Children.Add(Plot(spin, w, h, max, duration, AccentInk.Fill));
        CurveCanvas.Children.Add(Plot(one, w, h, max, duration, (Brush)Application.Current.Resources["ButterBrush"]));

        var label = new TextBlock
        {
            Text = $"{Math.Round(VM.GlideMs)} ms",
            Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"],
            Foreground = FaintInk.Fill,
        };
        Canvas.SetLeft(label, Math.Min(glideX + 4, w - 44));
        Canvas.SetTop(label, 0);
        CurveCanvas.Children.Add(label);
    }

    private static Polyline Plot(List<Preview.Sample> samples, double w, double h, double max, double duration, Brush brush)
    {
        var line = new Polyline { Stroke = brush, StrokeThickness = 2.5, StrokeLineJoin = PenLineJoin.Round };
        var step = Math.Max(1, samples.Count / 300);
        for (var i = 0; i < samples.Count; i += step)
        {
            var s = samples[i];
            line.Points.Add(new Point(s.T / duration * w, h - s.Pos / max * h));
        }
        return line;
    }

    // ---- try it -----------------------------------------------------------------------------

    private void BuildTryContent()
    {
        TryContent.RenderTransform = _tryShift;
        var even = RowInk.Fill;
        string[] words = ["Smooth as butter", "Makhon glides each notch", "Spin fast to accelerate", "Reverse any time",
                          $"{KeyCombo.Spoken(VM.PreciseKeys)} for precise steps", $"{KeyCombo.Spoken(VM.FastKeys)} to go fast",
                          $"{KeyCombo.Spoken(VM.SidewaysKeys)} for sideways", "Click to stop a glide"];
        for (var i = 0; i < 120; i++)
        {
            var row = new Grid { Height = 20, Background = i % 2 == 0 ? even : null };
            row.Children.Add(new TextBlock
            {
                Text = $"{i + 1,3}   {words[i % words.Length]}",
                FontFamily = new FontFamily("Cascadia Mono, Consolas"),
                FontSize = 12,
                VerticalAlignment = VerticalAlignment.Center,
                Margin = new Thickness(10, 0, 0, 0),
            });
            TryContent.Children.Add(row);
        }
    }

    private void TryArea_SizeChanged(object sender, SizeChangedEventArgs e)
    {
        TryCanvas.Clip = new RectangleGeometry { Rect = new Rect(0, 0, e.NewSize.Width, e.NewSize.Height) };
        TryContent.Width = e.NewSize.Width;
    }

    private void TryArea_PointerWheelChanged(object sender, PointerRoutedEventArgs e)
    {
        var props = e.GetCurrentPoint(TryArea).Properties;
        if (props.IsHorizontalMouseWheel) return;
        var delta = props.MouseWheelDelta;
        var maxOffset = Math.Max(0, 120 * 20 - TryArea.ActualHeight);
        _tryOffset = Math.Clamp(_tryOffset - delta * PxPerUnit, 0, maxOffset);
        _tryShift.Y = -_tryOffset;
        _wheel.Add((_clock.Elapsed.TotalSeconds, delta));
        e.Handled = true;
        StartRendering();
    }

    private void StartRendering()
    {
        if (_rendering) return;
        _rendering = true;
        CompositionTarget.Rendering += OnRendering;
    }

    private void StopRendering()
    {
        if (!_rendering) return;
        _rendering = false;
        CompositionTarget.Rendering -= OnRendering;
    }

    private void OnRendering(object? sender, object e)
    {
        DrawSpeed();
        if (_wheel.Count == 0) StopRendering();
    }

    private void SpeedCanvas_SizeChanged(object sender, SizeChangedEventArgs e) => DrawSpeed();

    private void DrawSpeed()
    {
        var now = _clock.Elapsed.TotalSeconds;
        const double span = 2.0, bucket = 0.034;
        _wheel.RemoveAll(x => now - x.T > span + bucket);
        var w = SpeedCanvas.ActualWidth;
        var h = SpeedCanvas.ActualHeight;
        if (w < 10) return;

        var buckets = (int)(span / bucket);
        var speeds = new double[buckets];
        foreach (var (t, d) in _wheel)
        {
            var i = (int)((now - t) / bucket);
            if (i >= 0 && i < buckets) speeds[buckets - 1 - i] += Math.Abs(d) * PxPerUnit / bucket;
        }
        var peak = Math.Max(600, speeds.Max());
        var line = new Polyline { Stroke = (Brush)Application.Current.Resources["ButterBrush"], StrokeThickness = 2 };
        for (var i = 0; i < buckets; i++)
            line.Points.Add(new Point(w * i / (buckets - 1), h - 1 - speeds[i] / peak * (h - 2)));
        SpeedCanvas.Children.Clear();
        SpeedCanvas.Children.Add(line);
    }
}
