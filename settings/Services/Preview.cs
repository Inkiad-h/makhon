namespace Makhon.Settings.Services;

/// <summary>A small copy of the core's physics (core/src/physics.rs) used only to draw the
/// preview graphs. The core is the source of truth; keep the formulas in step.</summary>
internal static class Preview
{
    private const double SpringT95 = 4.7438644;
    private const double ExpT95 = 2.9957323;

    public readonly record struct Sample(double T, double Pos, double Vel);

    public sealed record Params(double Distance, double GlideMs, bool Spring, bool Accel, double AccelMax, double Sensitivity);

    private static double Multiplier(Params p, double rate)
    {
        if (!p.Accel || p.AccelMax <= 1) return 1;
        var s = Math.Clamp(p.Sensitivity, 0, 1);
        var start = 16 + (5 - 16) * s;
        var full = start + (30 + (12 - 30) * s);
        var t = Math.Clamp((rate - start) / (full - start), 0, 1);
        return 1 + (p.AccelMax - 1) * t * t * (3 - 2 * t);
    }

    /// <summary>Simulate notches (all in one direction) at the given times.</summary>
    public static List<Sample> Run(Params p, IReadOnlyList<double> notchTimes, double duration, double dt = 0.002)
    {
        var samples = new List<Sample>();
        double target = 0, pos = 0, vel = 0, rate = 0, last = double.NaN;
        var glide = Math.Max(0.016, p.GlideMs / 1000);
        var next = 0;
        for (double t = 0; t <= duration; t += dt)
        {
            while (next < notchTimes.Count && notchTimes[next] <= t)
            {
                if (!double.IsNaN(last))
                {
                    var gap = Math.Max(0.004, notchTimes[next] - last);
                    rate = gap > 0.35 ? 0 : (rate == 0 ? 1 / gap : 0.6 * rate + 0.4 / gap);
                }
                last = notchTimes[next];
                target += p.Distance * Multiplier(p, rate);
                next++;
            }
            var e0 = pos - target;
            if (p.Spring)
            {
                var w = SpringT95 / glide;
                var k = Math.Exp(-w * dt);
                var a = vel + w * e0;
                var e1 = (e0 + a * dt) * k;
                vel = (vel - w * a * dt) * k;
                pos = target + e1;
            }
            else
            {
                var tau = glide / ExpT95;
                var e1 = e0 * Math.Exp(-dt / tau);
                vel = -e1 / tau;
                pos = target + e1;
            }
            samples.Add(new Sample(t, pos, vel));
        }
        return samples;
    }
}
